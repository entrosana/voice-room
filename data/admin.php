<?php
/**
 * Owner CLI for the voice room, run on the Infomaniak VPS (php 8.5):
 *   php ~/voice-data/admin.php who                       who is in the rooms right now (private rooms: how many)
 *   php ~/voice-data/admin.php rooms                     the rooms: main, the owner's, the private ones
 *   php ~/voice-data/admin.php kick <identity|all>
 *   php ~/voice-data/admin.php backend                   which media server new joins use
 *   php ~/voice-data/admin.php backend set <infomaniak|cloud> [--force]
 *   php ~/voice-data/admin.php log [n]                   last n join attempts (default 20)
 *   php ~/voice-data/admin.php setpw < pw                set the room password (stdin, one line)
 *   php ~/voice-data/admin.php setowner < pw             set the owner password for /switch
 * Normally called through `voice-room` on e14.
 */
declare(strict_types=1);

if (PHP_SAPI !== 'cli') {
    http_response_code(404);
    exit;
}
require __DIR__ . '/lib.php';

$cfg = voice_cfg();
$cmd = $argv[1] ?? 'who';

function people_or_die(array $cfg): array
{
    $ps = room_people($cfg);
    if ($ps === null) {
        fwrite(STDERR, VOICE_BACKEND_LABEL[$cfg['backend']] . " did not answer\n");
        exit(1);
    }
    return $ps;
}

function write_hash(string $file, string $pw): void
{
    $tmp = VOICE_DATA . "/$file.new";
    $old = umask(077);
    file_put_contents($tmp, password_hash($pw, PASSWORD_BCRYPT, ['cost' => 11]) . "\n");
    umask($old);
    chmod($tmp, 0600);
    rename($tmp, VOICE_DATA . "/$file");
}

switch ($cmd) {
    case 'who':
        $ps = people_everywhere($cfg);
        $where = VOICE_BACKEND_LABEL[$cfg['backend']];
        if ($ps === null) {
            fwrite(STDERR, "$where did not answer\n");
            exit(1);
        }
        $priv = 0;
        foreach (rooms_now($cfg) ?? [] as $lk => $n) {
            $rid = room_of_lk($cfg, (string)$lk);
            $priv += ($rid !== null && $rid[0] === 'x') ? $n : 0;
        }
        if (!$ps) {
            echo "all rooms on $where: empty" . ($priv ? " (private rooms: $priv)" : '') . "\n";
            break;
        }
        echo count($ps) . " in the rooms on $where" . ($priv ? " (+ $priv in private rooms)" : '') . "\n";
        foreach ($ps as $p) {
            $since = $p['joined_at'] ? date('H:i', $p['joined_at']) : '?';
            $rn = (room_get($p['room']) ?? ['name' => $p['room']])['name'];
            printf("  %-18s %-24s %-28s since %s  %s\n", $rn, $p['name'], $p['identity'], $since, $p['mic']);
        }
        break;

    case 'rooms':
        $now = rooms_now($cfg) ?? [];
        $count = function (string $id) use ($now, $cfg) { return (int)($now[room_lk($cfg, $id)] ?? 0); };
        printf("  %-12s %-24s %s\n", 'main', ROOM_MAIN_NAME, 'room password · ' . $count('main') . ' in it');
        $all = rooms_load();
        foreach (array_keys($all) as $id) {
            $r = room_get((string)$id, $all);
            if ($r === null) {
                continue;
            }
            $how = $r['kind'] === 'private' ? ($r['own_pw'] ? 'private, end-to-end encrypted' : 'private, open, not encrypted')
                : ($r['closed'] ? 'CLOSED' : ($r['own_pw'] ? 'own password' : 'open, no password'));
            printf("  %-12s %-24s %s\n", $id, $r['name'], "$how · " . $count((string)$id) . ' in it · ' . room_link($cfg, $r));
        }
        break;

    case 'kick':
        $who = $argv[2] ?? '';
        if ($who === '') {
            fwrite(STDERR, "usage: admin.php kick <identity|all>\n");
            exit(2);
        }
        $everyone = people_everywhere($cfg) ?? [];   // the main room and the owner's rooms
        $ids = [];
        foreach ($everyone as $p) {
            if ($who === 'all' || $p['identity'] === $who) {
                $ids[] = [$p['identity'], $p['room']];
            }
        }
        foreach ($ids as [$id, $rid]) {
            [$st] = twirp($cfg, 'RemoveParticipant', ['room' => room_lk($cfg, $rid), 'identity' => $id]);
            echo ($st === 200 ? 'removed ' : "failed ($st) ") . $id . ($rid !== 'main' ? " ($rid)" : '') . "\n";
        }
        if (!$ids) {
            echo "nobody to remove\n";
        }
        break;

    case 'backend':
        if (($argv[2] ?? '') === 'set') {
            [$ok, $msg] = voice_switch((string)($argv[3] ?? ''), in_array('--force', $argv, true), 'cli');
            echo $msg, "\n";
            exit($ok ? 0 : 1);
        }
        $have = array_keys(voice_backends());
        echo 'new joins use: ' . VOICE_BACKEND_LABEL[$cfg['backend']] . " ({$cfg['ws_url']})\n";
        echo 'configured: ' . ($have ? implode(', ', $have) : 'only config.php (legacy)') . "\n";
        break;

    case 'person':   // personal links: person add <name> | list | newlink <id|name> | revoke <id|name>
        $sub = $argv[2] ?? 'list';
        $arg = trim(implode(' ', array_slice($argv, 3)));
        if ($sub === 'add') {
            try {
                [$id, $key] = person_add($arg);
            } catch (InvalidArgumentException $e) {
                fwrite(STDERR, $e->getMessage() . "\n");
                exit(2);
            }
            echo 'personal link for ' . clean_name($arg) . " ($id), shown once; with it they choose their own password, once:\n" . personal_link($cfg, $key) . "\n";
        } elseif ($sub === 'newlink') {   // forgot their password: old password and logins stop working
            $r = person_relink($arg);
            if ($r === null) {
                echo "no single active person matches '$arg'\n";
                exit(1);
            }
            echo 'new link for ' . people_load()[$r[0]]['name'] . " ({$r[0]}), shown once; their old password and logins no longer work:\n"
                . personal_link($cfg, $r[1]) . "\n";
        } elseif ($sub === 'revoke') {
            $id = person_revoke($arg);
            echo $id !== null ? "revoked $id\n" : "no single active person matches '$arg'\n";
            exit($id !== null ? 0 : 1);
        } else {
            $all = people_load();
            if (!$all) {
                echo "no personal links yet\n";
                break;
            }
            foreach ($all as $id => $p) {
                printf("  %-10s %-24s created %s  last seen %-16s  %s%s\n", $id, $p['name'], date('Y-m-d', (int)$p['created']),
                    $p['last_seen'] ? date('Y-m-d H:i', (int)$p['last_seen']) : 'never',
                    !empty($p['pw_hash']) ? 'own password, ' . count((array)($p['logins'] ?? [])) . ' login(s)' : 'no password yet',
                    (!empty($p['invited_as']) && $p['invited_as'] !== $p['name'] ? '  (invited as ' . $p['invited_as'] . ')' : '')
                    . (!empty($p['revoked']) ? '  REVOKED' : ''));
            }
        }
        break;

    case 'sample':   // cron, every minute: count who is in the rooms, own SFU load
        usage_sample();
        ip_scrub();   // the join log's IP addresses, once a day even on days nobody joins
        calls_sweep();   // rings nobody answered (a caller who left stops asking): "Missed call" (CALLS.md)
        break;

    case 'contacts':   // contacts and calls (CALLS.md): how many, no names
        $c = contacts_load();
        $k = calls_load();
        $live = count(array_filter($k['calls'], function ($x) { return in_array($x['state'], ['ringing', 'answering'], true); }));
        echo count($c['pairs']) . ' connected pair(s), ' . count($c['requests']) . ' open request(s), ' . count($k['calls'])
            . " call(s) in the last 10 minutes ($live ringing)\n";
        break;

    case 'usage':
        $u = usage_load();
        foreach (['cloud', 'infomaniak'] as $b) {
            $x = $u[$b] ?? ['minutes' => 0, 'peak' => 0, 'data_bytes' => 0];
            printf("%-10s %6d participant-minutes this month, peak %d, ~%.2f GB sent (estimate)\n", $b, $x['minutes'], $x['peak'], $x['data_bytes'] / 1e9);
        }
        $s = $u['sfu'] ?? [];
        echo !empty($s['pid']) ? "Infomaniak SFU: pid {$s['pid']}, cpu " . ($s['cpu_now'] ?? '?') . "% (peak {$s['cpu_peak']}%), {$s['rss_mb']} MB\n" : "Infomaniak SFU: not running\n";
        break;

    case 'ownerkey':   // owner link key on stdin; only its hash is stored
        $key = rtrim((string)fgets(STDIN), "\r\n");
        if (!preg_match('/^[A-Za-z0-9_-]{20,64}$/', $key)) {
            fwrite(STDERR, "bad key\n");
            exit(2);
        }
        $old = umask(077);
        file_put_contents(VOICE_DATA . '/owner.key.hash', hash('sha256', 'voice-room-owner|' . $key) . "\n");
        umask($old);
        if (strlen((string)@file_get_contents(VOICE_DATA . '/owner.secret')) < 32) {
            $old = umask(077);
            file_put_contents(VOICE_DATA . '/owner.secret', random_bytes(32));
            umask($old);
        }
        echo "owner link set (the previous owner link stops working)\n";
        break;

    case 'notify':   // notify [list] | notify test  (devices with "Tell me when someone joins" on)
        $st = json_decode((string)@file_get_contents(SUBS_FILE), true);
        $subs = is_array($st) ? ($st['subs'] ?? []) : [];
        if (($argv[2] ?? 'list') === 'test') {
            foreach ($subs as $sid => $s) {
                $code = push_any($s, ['title' => 'Test from the owner', 'body' => 'Voice Room notifications work on this device.', 'tag' => 'voice-room-test', 'url' => '/']);
                echo "  $sid -> HTTP $code" . ($code >= 200 && $code < 300 ? ' (delivered to the push service)' : '') . "\n";
            }
            echo $subs ? '' : "no devices have notifications on\n";
            break;
        }
        $people = people_load();
        echo count($subs) . " device(s) get notifications\n";
        foreach ($subs as $sid => $s) {
            $who = $s['person'] !== '' ? ($s['person'] === 'owner' ? 'owner' : ($people[$s['person']]['name'] ?? $s['person'])) : '(room password)';
            $what = (($s['joins'] ?? true) !== false ? 'joins' : '') . (($s['calls'] ?? true) !== false && $s['person'] !== '' ? ' calls' : '')
                . (in_array('call', (array)($s['caps'] ?? []), true) ? ' (ring screen)' : '');
            printf("  %-18s %-22s %-32s %-26s since %s\n", $sid, $who, !empty($s['fcm']) ? 'Android app (FCM)' : parse_url($s['endpoint'], PHP_URL_HOST),
                trim($what), date('Y-m-d', (int)$s['created']));
        }
        break;

    case 'setpw':   // new room password on stdin (one line); only the bcrypt hash is stored
        $pw = rtrim((string)fgets(STDIN), "\r\n");
        if (strlen($pw) < 4) {
            fwrite(STDERR, "password too short (4 characters minimum)\n");
            exit(2);
        }
        write_hash('password.hash', $pw);
        echo "password updated\n";
        break;

    case 'setowner':   // owner password for /switch on stdin; also makes sure the cookie key exists
        $pw = rtrim((string)fgets(STDIN), "\r\n");
        if (strlen($pw) < 4) {
            fwrite(STDERR, "owner password too short (4 characters minimum)\n");
            exit(2);
        }
        write_hash('owner.hash', $pw);
        if (strlen((string)@file_get_contents(VOICE_DATA . '/owner.secret')) < 32) {
            $old = umask(077);
            file_put_contents(VOICE_DATA . '/owner.secret', random_bytes(32));
            umask($old);
        }
        echo "owner password updated (existing /switch sign-ins are logged out)\n";
        break;

    case 'ipscrub':   // remove IP addresses older than IP_KEEP_DAYS from the join log now (also runs once a day by itself)
        echo ip_scrub(true) . ' line(s) changed; IP addresses older than ' . IP_KEEP_DAYS . " days are now ip=-\n";
        break;

    case 'ownerunlock':   // reopen a paused owner password sign-in (SECURITY-HARDENING.md item 1)
        $st = owner_pw_state();
        echo owner_pw_unlock('cli') ? "owner password sign-in reopened\n" : "owner password sign-in was not paused ({$st['fails']} wrong in 24 h)\n";
        break;

    case 'log':
        $n = max(1, (int)($argv[2] ?? 20));
        $f = VOICE_DATA . '/state/joins.log';
        $lines = is_file($f) ? file($f, FILE_IGNORE_NEW_LINES) : [];
        echo implode("\n", array_slice($lines, -$n)), $lines ? "\n" : "no joins logged yet\n";
        break;

    default:
        fwrite(STDERR, "usage: admin.php who | rooms | ipscrub | kick <identity|all> | backend [set infomaniak|cloud [--force]] | person [add <name>|list|newlink <id|name>|revoke <id|name>] | log [n] | setpw | setowner\n");
        exit(2);
}
