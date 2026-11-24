# nginx on the VPS (live since 2026-11-24 20:30)

Copies of the live config on the Infomaniak VPS (`ssh voicehost`), taken 2026-11-24 23:16:

- `voice.conf` → `/etc/nginx/conf.d/voice.conf` (the site: TLS, HTTP/3, the page allowlist, headers, PHP)
- `nginx.conf` → `/etc/nginx/nginx.conf`

They replace `site/.htaccess`, which only applied on Metanet's Apache and is not read by nginx.
After a change on the VPS, copy the file back here (`scp voicehost:/etc/nginx/conf.d/voice.conf .`) and commit.
