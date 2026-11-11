package main

import (
	"crypto/sha256"
	"encoding/base64"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"testing"
	"time"
)

func TestNewer(t *testing.T) {
	for _, c := range []struct {
		a, b string
		want bool
	}{
		{"2.2", "2.1.1", true}, {"2.1.1", "2.2", false}, {"2.2", "2.2.0", false}, {"2.2.0", "2.2", false},
		{"2.10", "2.9", true}, {"3", "2.99.99", true}, {"2.1.1", "2.1", true}, {"2.1", "2.1", false},
	} {
		if got := newer(c.a, c.b); got != c.want {
			t.Errorf("newer(%q, %q) = %v, want %v", c.a, c.b, got, c.want)
		}
	}
}

func goodRelease(body []byte) release {
	s := sha256.Sum256(body)
	return release{Version: "9.9", Exe: "VoiceRoom.exe", SHA256: hex.EncodeToString(s[:]), Size: int64(len(body))}
}

func TestReleaseValid(t *testing.T) {
	ok := goodRelease([]byte("x"))
	if err := ok.valid(); err != nil {
		t.Fatalf("good release refused: %v", err)
	}
	for name, r := range map[string]release{
		"version": {Version: "2.x", Exe: ok.Exe, SHA256: ok.SHA256, Size: 1},
		"exe":     {Version: "2.2", Exe: "../evil.exe", SHA256: ok.SHA256, Size: 1},
		"sha":     {Version: "2.2", Exe: ok.Exe, SHA256: "abc", Size: 1},
		"size":    {Version: "2.2", Exe: ok.Exe, SHA256: ok.SHA256, Size: 0},
	} {
		if r.valid() == nil {
			t.Errorf("bad %s accepted", name)
		}
	}
}

func TestLatestRelease(t *testing.T) {
	want := goodRelease([]byte("exe"))
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		_ = json.NewEncoder(w).Encode(want)
	}))
	defer srv.Close()
	got, err := latestRelease(srv.Client(), srv.URL)
	if err != nil || got != want {
		t.Fatalf("latestRelease = %+v, %v; want %+v", got, err, want)
	}
}

func TestFetchVerified(t *testing.T) {
	body := make([]byte, 300<<10)
	for i := range body {
		body[i] = byte(i * 7)
	}
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) { _, _ = w.Write(body) }))
	defer srv.Close()
	dir := t.TempDir()
	dst := filepath.Join(dir, "VoiceRoom.exe.new")

	var steps []int
	if err := fetchVerified(srv.Client(), srv.URL, dst, goodRelease(body), func(p int) { steps = append(steps, p) }); err != nil {
		t.Fatalf("good download refused: %v", err)
	}
	if b, _ := os.ReadFile(dst); len(b) != len(body) {
		t.Fatalf("file has %d bytes, want %d", len(b), len(body))
	}
	if len(steps) == 0 || steps[len(steps)-1] != 100 {
		t.Errorf("progress steps %v, want ending at 100", steps)
	}

	bad := goodRelease(body)
	bad.SHA256 = goodRelease([]byte("other")).SHA256
	if err := fetchVerified(srv.Client(), srv.URL, dst, bad, nil); err == nil {
		t.Fatal("wrong fingerprint accepted")
	}
	if _, err := os.Stat(dst); !errors.Is(err, os.ErrNotExist) {
		t.Error("a refused download was left on disk")
	}

	small := goodRelease(body[:1000])
	if err := fetchVerified(srv.Client(), srv.URL, dst, small, nil); err == nil {
		t.Fatal("download larger than announced accepted")
	}
}

func TestSwapIn(t *testing.T) {
	dir := t.TempDir()
	exe, fresh := filepath.Join(dir, "VoiceRoom.exe"), filepath.Join(dir, "VoiceRoom.exe.new")
	_ = os.WriteFile(exe, []byte("old"), 0o755)
	_ = os.WriteFile(fresh, []byte("new"), 0o755)
	if err := swapIn(exe, fresh); err != nil {
		t.Fatal(err)
	}
	if b, _ := os.ReadFile(exe); string(b) != "new" {
		t.Errorf("exe holds %q, want new", b)
	}
	if b, _ := os.ReadFile(exe + ".old"); string(b) != "old" {
		t.Errorf("exe.old holds %q, want old", b)
	}
	// a missing download leaves the running EXE where it was
	if err := swapIn(exe, filepath.Join(dir, "missing")); err == nil {
		t.Fatal("swap with a missing file succeeded")
	}
	if b, _ := os.ReadFile(exe); string(b) != "new" {
		t.Errorf("after a failed swap exe holds %q", b)
	}
}

func TestVersionInTitle(t *testing.T) {
	for in, want := range map[string]string{"Voice Room 2.3.1": "2.3.1", "Voice Room": "0", "Voice Room beta": "0"} {
		if got := versionInTitle(in); got != want {
			t.Errorf("versionInTitle(%q) = %q, want %q", in, got, want)
		}
	}
	if !newer("2.3.1", versionInTitle("Voice Room")) || newer("2.3.1", versionInTitle("Voice Room 2.3.1")) {
		t.Error("an old copy (plain title) must count as older, the same version not")
	}
}

func TestGrantPersonAndText(t *testing.T) {
	p := base64.RawURLEncoding.EncodeToString([]byte(`{"p":"owner","d":"dev","i":"G~1","t":1}`))
	if got := grantPerson(p + ".sig"); got != "owner" {
		t.Errorf("grantPerson = %q, want owner", got)
	}
	if got := grantPerson("garbage"); got != "" {
		t.Errorf("grantPerson(garbage) = %q", got)
	}
	if got := joinedText([]string{"Simsn"}); got != "Simsn Joined" {
		t.Errorf("joinedText = %q", got)
	}
	if got := joinedText([]string{"A", "B"}); got != "A, B Joined" {
		t.Errorf("joinedText = %q", got)
	}
}

func TestJoinFeed(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		var in map[string]interface{}
		_ = json.NewDecoder(r.Body).Decode(&in)
		if in["feed"] != "good" {
			w.WriteHeader(http.StatusUnauthorized)
			return
		}
		if in["after"].(float64) < 0 {
			_, _ = w.Write([]byte(`{"n":7,"joins":[]}`))
			return
		}
		_, _ = w.Write([]byte(`{"n":8,"joins":[{"n":8,"t":1,"name":"Simsn","person":"p1"}]}`))
	}))
	defer srv.Close()
	n, js, err := joinFeed(srv.Client(), srv.URL, "good", -1)
	if err != nil || n != 7 || len(js) != 0 {
		t.Fatalf("first look = %d %v %v, want 7 and no joins", n, js, err)
	}
	n, js, err = joinFeed(srv.Client(), srv.URL, "good", 7)
	if err != nil || n != 8 || len(js) != 1 || js[0].Name != "Simsn" {
		t.Fatalf("next look = %d %v %v", n, js, err)
	}
	if _, _, err := joinFeed(srv.Client(), srv.URL, "bad", 7); !errors.Is(err, errGrant) {
		t.Fatalf("refused proof gave %v", err)
	}
}

func TestListenJoins(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Query().Get("g") != "good" {
			w.WriteHeader(http.StatusUnauthorized)
			return
		}
		w.Header().Set("Content-Type", "text/event-stream")
		fmt.Fprint(w, "retry: 5000\n: hello\n\n: ping\n\nid: 9\nevent: join\ndata: {\"n\":9,\"name\":\"Simsn\",\"person\":\"p1\"}\n\n")
		if r.URL.Query().Get("hang") == "" {
			return // the stream ends
		}
		w.(http.Flusher).Flush()
		<-r.Context().Done() // a dead line: nothing more comes
	}))
	defer srv.Close()

	opened := false
	var got []feedJoin
	err := listenJoins(srv.Client(), srv.URL+"?g=good", time.Second, func() { opened = true }, func(j feedJoin) { got = append(got, j) })
	if !opened || len(got) != 1 || got[0].N != 9 || got[0].Name != "Simsn" {
		t.Fatalf("opened=%v joins=%+v err=%v", opened, got, err)
	}
	if err := listenJoins(srv.Client(), srv.URL+"?g=bad", time.Second, func() {}, func(feedJoin) {}); !errors.Is(err, errGrant) {
		t.Fatalf("refused proof gave %v", err)
	}
	start := time.Now()
	got = nil
	_ = listenJoins(srv.Client(), srv.URL+"?g=good&hang=1", 300*time.Millisecond, func() {}, func(j feedJoin) { got = append(got, j) })
	if d := time.Since(start); d > 3*time.Second || len(got) != 1 {
		t.Fatalf("silent line: returned after %v with %d joins, want soon with 1", d, len(got))
	}
}

func TestPeek(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		var in map[string]string
		_ = json.NewDecoder(r.Body).Decode(&in)
		if in["peek"] != "good" {
			w.WriteHeader(http.StatusUnauthorized)
			return
		}
		_, _ = w.Write([]byte(`{"people":[{"name":"Simsn","id":"Simsn~1","person":"p1"}]}`))
	}))
	defer srv.Close()
	ps, err := peek(srv.Client(), srv.URL, "good")
	if err != nil || len(ps) != 1 || ps[0].Name != "Simsn" {
		t.Fatalf("peek = %+v, %v", ps, err)
	}
	if _, err := peek(srv.Client(), srv.URL, "bad"); !errors.Is(err, errGrant) {
		t.Fatalf("refused proof gave %v, want errGrant", err)
	}
}
