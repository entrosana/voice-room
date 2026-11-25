# nginx on the VPS (live since 2026-11-24 20:30)

Copies of the live config on the Infomaniak VPS (`ssh voicehost`), taken 2026-11-24 23:16:

- `voice.conf` → `/etc/nginx/conf.d/voice.conf` (the site: TLS, HTTP/3, the page allowlist, headers, PHP)
- `nginx.conf` → `/etc/nginx/nginx.conf`
- `snippets/voice-headers.conf` → `/etc/nginx/snippets/voice-headers.conf` (security headers for the whole site, incl. HSTS and Alt-Svc for HTTP/3)
- `snippets/voice-php.conf` → `/etc/nginx/snippets/voice-php.conf` (PHP-FPM; hides the HSTS and nosniff headers the pages still send themselves, so each goes out once; since 2026-11-24 23:45)

The snippets are written by `provision.sh` from e14 `~/voice-vps/conf/`; keep that copy and this one the same.

They replace `site/.htaccess`, which only applied on Metanet's Apache and is not read by nginx.
After a change on the VPS, copy the file back here (`scp voicehost:/etc/nginx/conf.d/voice.conf .`) and commit.
