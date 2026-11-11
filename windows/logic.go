// The parts of Voice Room for Windows that need no Windows: asking the server
// who is in the room, and updating the app itself. Kept apart from main.go so
// they are tested on Linux too (logic_test.go: go test).
package main

import (
	"bufio"
	"bytes"
	"context"
	"crypto/sha256"
	"encoding/base64"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"os"
	"regexp"
	"strconv"
	"strings"
	"time"
)

// version of this app: also in winres/winres.json, and what publish.sh announces.
const version = "2.4.1"

// ------------------------------------------------- who is in the room

type person struct {
	Name   string `json:"name"`
	ID     string `json:"id"`
	Person string `json:"person"`
}

var errGrant = errors.New("join proof refused")

func peek(c *http.Client, url, grant string) ([]person, error) {
	body, _ := json.Marshal(map[string]string{"peek": grant})
	req, err := http.NewRequest(http.MethodPost, url, bytes.NewReader(body))
	if err != nil {
		return nil, err
	}
	req.Header.Set("Content-Type", "application/json")
	req.Header.Set("User-Agent", "VoiceRoom-Windows/"+version)
	resp, err := c.Do(req)
	if err != nil {
		return nil, err
	}
	defer resp.Body.Close()
	if resp.StatusCode == http.StatusUnauthorized {
		return nil, errGrant
	}
	if resp.StatusCode != http.StatusOK {
		return nil, errors.New(resp.Status)
	}
	var r struct {
		People []person `json:"people"`
	}
	if err := json.NewDecoder(resp.Body).Decode(&r); err != nil {
		return nil, err
	}
	return r.People, nil
}

// A join as the server announced it (lib.php feed_add), numbered in order.
type feedJoin struct {
	N      int    `json:"n"`
	Name   string `json:"name"`
	Person string `json:"person"`
}

// joinFeed: the joins announced after number after (-1: none, just the current
// number), and the current number to ask after next time.
func joinFeed(c *http.Client, url, grant string, after int) (int, []feedJoin, error) {
	body, _ := json.Marshal(map[string]interface{}{"feed": grant, "after": after})
	req, err := http.NewRequest(http.MethodPost, url, bytes.NewReader(body))
	if err != nil {
		return after, nil, err
	}
	req.Header.Set("Content-Type", "application/json")
	req.Header.Set("User-Agent", "VoiceRoom-Windows/"+version)
	resp, err := c.Do(req)
	if err != nil {
		return after, nil, err
	}
	defer resp.Body.Close()
	if resp.StatusCode == http.StatusUnauthorized {
		return after, nil, errGrant
	}
	if resp.StatusCode != http.StatusOK {
		return after, nil, errors.New(resp.Status)
	}
	var r struct {
		N     int        `json:"n"`
		Joins []feedJoin `json:"joins"`
	}
	if err := json.NewDecoder(io.LimitReader(resp.Body, 64<<10)).Decode(&r); err != nil {
		return after, nil, err
	}
	return r.N, r.Joins, nil
}

// listenJoins holds the join stream (wss-front.mjs /events) open and calls
// onJoin for each join, onOpen once the server has let the stream in. It
// returns when the stream ends or fails, or stays silent longer than idle (the
// server pings every 25 s, so silence means the line is dead).
func listenJoins(c *http.Client, url string, idle time.Duration, onOpen func(), onJoin func(feedJoin)) error {
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	timer := time.AfterFunc(idle, cancel)
	defer timer.Stop()
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, url, nil)
	if err != nil {
		return err
	}
	req.Header.Set("Accept", "text/event-stream")
	req.Header.Set("User-Agent", "VoiceRoom-Windows/"+version)
	resp, err := c.Do(req)
	if err != nil {
		return err
	}
	defer resp.Body.Close()
	if resp.StatusCode == http.StatusUnauthorized {
		return errGrant
	}
	if resp.StatusCode != http.StatusOK {
		return errors.New(resp.Status)
	}
	onOpen()
	sc := bufio.NewScanner(resp.Body)
	var event, data string
	for sc.Scan() {
		timer.Reset(idle)
		line := sc.Text()
		switch {
		case line == "":
			if event == "join" && data != "" {
				var j feedJoin
				if json.Unmarshal([]byte(data), &j) == nil {
					onJoin(j)
				}
			}
			event, data = "", ""
		case strings.HasPrefix(line, "event:"):
			event = strings.TrimSpace(line[len("event:"):])
		case strings.HasPrefix(line, "data:"):
			data += strings.TrimSpace(line[len("data:"):])
		}
	}
	if err := sc.Err(); err != nil {
		return err
	}
	return io.EOF
}

// grantPerson: whose individual login the join proof belongs to ("owner", a
// person id, or "" for the room password), so your own other devices are not news.
func grantPerson(g string) string {
	p := g
	if i := strings.IndexByte(g, '.'); i >= 0 {
		p = g[:i]
	}
	b, err := base64.RawURLEncoding.DecodeString(p)
	if err != nil {
		return ""
	}
	var d struct {
		P string `json:"p"`
	}
	_ = json.Unmarshal(b, &d)
	return d.P
}

// joinedText: the whole join notification (owner, 2026-11-09: «just say: "User" Joined . nothing else»).
func joinedText(names []string) string {
	if len(names) == 0 {
		return ""
	}
	return strings.Join(names, ", ") + " Joined"
}

// ------------------------------------------------------------ updates
// download/windows.json on the site says which version is current (written by
// publish.sh after the EXE is uploaded): {"version", "exe", "sha256", "size"}.

type release struct {
	Version string `json:"version"`
	Exe     string `json:"exe"`
	SHA256  string `json:"sha256"`
	Size    int64  `json:"size"`
}

var (
	reVersion = regexp.MustCompile(`^[0-9]+(\.[0-9]+){0,3}$`)
	reSHA     = regexp.MustCompile(`^[0-9a-f]{64}$`)
)

func (r release) valid() error {
	switch {
	case !reVersion.MatchString(r.Version):
		return fmt.Errorf("bad version %q", r.Version)
	case r.Exe != "VoiceRoom.exe":
		return fmt.Errorf("bad file name %q", r.Exe)
	case !reSHA.MatchString(r.SHA256):
		return errors.New("bad sha256")
	case r.Size <= 0 || r.Size > 100<<20:
		return fmt.Errorf("bad size %d", r.Size)
	}
	return nil
}

func latestRelease(c *http.Client, url string) (release, error) {
	var r release
	req, err := http.NewRequest(http.MethodGet, url, nil)
	if err != nil {
		return r, err
	}
	req.Header.Set("Cache-Control", "no-cache")
	req.Header.Set("User-Agent", "VoiceRoom-Windows/"+version)
	resp, err := c.Do(req)
	if err != nil {
		return r, err
	}
	defer resp.Body.Close()
	if resp.StatusCode != http.StatusOK {
		return r, errors.New(resp.Status)
	}
	if err := json.NewDecoder(io.LimitReader(resp.Body, 4096)).Decode(&r); err != nil {
		return r, err
	}
	r.SHA256 = strings.ToLower(r.SHA256)
	return r, r.valid()
}

// versionInTitle: the version in a Voice Room window's title ("Voice Room 2.3.1"
// -> "2.3.1"); "0" for versions before 2.3.1, whose title was just "Voice Room".
func versionInTitle(t string) string {
	v := strings.TrimSpace(strings.TrimPrefix(t, "Voice Room"))
	if reVersion.MatchString(v) {
		return v
	}
	return "0"
}

// newer: is version a later than b? ("2.10" > "2.9", "2.2" == "2.2.0")
func newer(a, b string) bool {
	pa, pb := strings.Split(a, "."), strings.Split(b, ".")
	for i := 0; i < len(pa) || i < len(pb); i++ {
		var x, y int
		if i < len(pa) {
			x, _ = strconv.Atoi(pa[i])
		}
		if i < len(pb) {
			y, _ = strconv.Atoi(pb[i])
		}
		if x != y {
			return x > y
		}
	}
	return false
}

// fetchVerified downloads url to dst and keeps it only if size and SHA-256 are
// exactly what windows.json says. progress gets 0..100.
func fetchVerified(c *http.Client, url, dst string, r release, progress func(int)) error {
	req, err := http.NewRequest(http.MethodGet, url, nil)
	if err != nil {
		return err
	}
	req.Header.Set("Cache-Control", "no-cache")
	req.Header.Set("User-Agent", "VoiceRoom-Windows/"+version)
	resp, err := c.Do(req)
	if err != nil {
		return err
	}
	defer resp.Body.Close()
	if resp.StatusCode != http.StatusOK {
		return errors.New(resp.Status)
	}
	f, err := os.OpenFile(dst, os.O_CREATE|os.O_TRUNC|os.O_WRONLY, 0o755)
	if err != nil {
		return err
	}
	h := sha256.New()
	var got int64
	last := -1
	buf := make([]byte, 64<<10)
	for {
		n, rerr := resp.Body.Read(buf)
		if n > 0 {
			if got+int64(n) > r.Size {
				rerr = errors.New("download larger than announced")
			} else if _, werr := f.Write(buf[:n]); werr != nil {
				rerr = werr
			} else {
				h.Write(buf[:n])
				got += int64(n)
				if p := int(got * 100 / r.Size); p/10 != last/10 && progress != nil {
					last = p
					progress(p)
				}
			}
		}
		if rerr == io.EOF {
			break
		}
		if rerr != nil {
			f.Close()
			os.Remove(dst)
			return rerr
		}
	}
	if err := f.Close(); err != nil {
		os.Remove(dst)
		return err
	}
	if got != r.Size || hex.EncodeToString(h.Sum(nil)) != r.SHA256 {
		os.Remove(dst)
		return errors.New("the download did not match the published fingerprint")
	}
	return nil
}

// swapIn puts the verified download in place of the running EXE. Windows lets
// a running EXE be renamed (not overwritten), so: exe -> exe.old, new -> exe;
// the next start deletes exe.old. On any failure the old file is put back.
func swapIn(exe, fresh string) error {
	old := exe + ".old"
	_ = os.Remove(old)
	if err := os.Rename(exe, old); err != nil {
		return err
	}
	if err := os.Rename(fresh, exe); err != nil {
		_ = os.Rename(old, exe)
		return err
	}
	return nil
}
