# nginx on the VPS (live since 2026-11-24 20:30)

Copies of the live config on the Infomaniak VPS (`ssh voicehost`), taken 2026-11-24 23:16:

- `voice.conf` → `/etc/nginx/conf.d/voice.conf` (the site: TLS, HTTP/3, the page allowlist, headers, PHP)
- `nginx.conf` → `/etc/nginx/nginx.conf`
- `snippets/voice-headers.conf` → `/etc/nginx/snippets/voice-headers.conf` (security headers for the whole site, incl. HSTS and Alt-Svc for HTTP/3)
- `snippets/voice-php.conf` → `/etc/nginx/snippets/voice-php.conf` (PHP-FPM; hides the HSTS and nosniff headers the pages still send themselves, so each goes out once; since 2026-11-24 23:45)

The snippets are written by `provision.sh` from e14 `~/voice-vps/conf/`; keep that copy and this one the same.

`voice.conf` includes `/srv/voice/nginx/apk-version.conf` (owned by voiceroom, since 2026-11-25): a `map` naming the
Android version on offer. `/download/VoiceRoom.apk` without `?v=` is always the newest; with `?v=` only that version is
served, any other answers 410 Gone, so Chrome drops its old unfinished downloads instead of saving the new APK once more
under each old address. `android/publish.sh` rewrites the file at each publish (old and new version while the APK goes
up, then only the new one) and reloads nginx (`sudo systemctl reload nginx`, allowed for voiceroom). On a fresh VPS
create it before `nginx -t`, e.g. by running `android/publish.sh` or by hand with the current version.

They replace `site/.htaccess`, which only applied on Metanet's Apache and is not read by nginx.
After a change on the VPS, copy the file back here (`scp voicehost:/etc/nginx/conf.d/voice.conf .`) and commit.
