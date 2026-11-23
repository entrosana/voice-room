# server/: the one change on the site that the native app's owner dashboard needs

The native app draws the owner dashboard itself. For that the site must hand the dashboard out as data.
`owner-app-data.py` adds exactly that to a copy of `site/switch.php` (the page behind `/owner`):

- A request with the header `X-Voice-Room-App` gets JSON instead of the page: a GET everything the dashboard
  shows (in the page's own words), a POST of one of the page's own forms the message the page would show after it.
- The sign-in is the owner cookie, as for the page. Without it: 401. The same-origin check of the forms is untouched
  (a request with a foreign `Origin` gets 403, as before).
- A web page on another site cannot send that header without this server's say, which it never gives. Without
  the header everything is as before: the page itself is not touched (checked on the bench: same HTML, the
  forms still redirect).

**State: live since 2026-11-23, 11:28 (10:28:49 UTC), on the owner's «Deploy it».** `site/switch.php` in the
working tree carries the change and is the file that is live (same md5); it is not committed. The file that was
live before is in `archive/pre-dashdata-20261123-1128/switch.php` (to go back: put that file in place the same
way, upload beside it, compare, `php -l`, move).

How it was put there (only this one file, not `voice-room deploy`, which pushes everything):

    python3 -I windows-rust/server/owner-app-data.py site/switch.php && php -l site/switch.php
    rsync -t --chmod=F644 site/switch.php metanet:tmp/switch.php.new     # then: same md5 there as here?
    ssh -n metanet 'php -l ~/tmp/switch.php.new && mv -f ~/tmp/switch.php.new ~/voice.entrosana.com/switch.php'

Checked before: the live file was the repository's (md5), all rooms were empty, the web dashboard's HTML is the
same with and without the change (bench, signed in and signed out, byte for byte), and the new data code ran on
the server against the real data (a one-off script printing only field names and counts, removed again).
Checked after, without signing in as owner: with the header and no sign-in the site answers 401 `{"error":"login"}`
as JSON; the web sign-in page is byte for byte as before; the room page and the room list answer; `voice-guard
check` passes; the rooms were still empty. **Not checked live:** the signed-in answer through the web server's
own PHP (a sign-in as owner from here would have rung the owner's phone). A site without the change makes the
app's card say so and offer the browser.

Tested on the bench: 401 without sign-in; data with it; new room, refused name, new personal link (shown once),
wrong current password, passwords that differ, foreign Origin 403, the page's own form still 303; and by clicks in
the native app (see ../RESULT.md).
