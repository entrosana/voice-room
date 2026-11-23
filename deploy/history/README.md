# deploy/history: the deploy scripts that were really used (2026-11-11 to 11-18)

Kept as they ran (paths as on e14 then), as the record of how single files went live: the live file compared
with git first, a copy into archive/, rsync to a temporary name, md5 compared on the server, `php -l` there,
then `mv` into place, then the page checked from outside. `voice-room deploy` does the same now for every file
(voice-room, "deploy"). Use that, not these.
