# First installation

Run these steps as root on Debian 13. Install nftables, Python 3.12 and Caddy 2.11.9 or a newer 2.11 first; older
ones have known holes. The Caddy package must create its `caddy` user. Create the two mount points, add their mounts to
`fstab`, mount them, and check them with `findmnt` before continuing.

1. Install `house.sysusers` as `/etc/sysusers.d/house.conf` and run `systemd-sysusers`.
   Run `id -u house`, `id -u hue-reader` and `id -u house-looks`, then `getent group house-readers`; stop unless the
   values are 490, 491, 492 and 480 respectively.
2. Create `/etc/house` and `/etc/hue-reader`. Start with these settings, adding `socket` and
   `readers` and replacing `home` as `house/README.md` describes for a real home (reader UID 491):
   ```json
   {"address": "https://home.example.com", "port": 8080, "book": "/var/lib/house/book.json",
    "last_book": "/var/lib/house-last/book/last.json", "machine": "/run/house-machine/machine",
    "home": "invented"}
   ```
3. Save that as `/etc/house/settings.json`, and save the owner's thing list as `lamps.json`.
4. Put `ca.pem`, `ca.sha256`, `binding.json` and `app.key` in `/etc/hue-reader/bridge`, following
   `docs/hue-reader.md`. The folder is 0700 and `app.key` is 0600, both owned by `hue-reader`.
   In a house without a bridge this folder stays empty and the settings have no `readers`. Then the reader never starts.
5. Install `house.tmpfiles` as `/etc/tmpfiles.d/house.conf` and run `systemd-tmpfiles --create`.
   It fixes the configuration modes: settings root:house 0640, lamps root:root 0644.
6. Install `by_key.py`, `house_look.py`, `house_release.py`, `kept.py`, `left.py`, `loaded.py`, `offered.py`,
   `parcel.py`, `signed.py` and `version.py` out of `deploy/`, and `security/run_program.py`, below
   `/usr/local/lib/house`, in folders with the same names, all root:root 0644.
   Install all service files and `house-look.timer` in `/etc/systemd/system`, then run `systemctl daemon-reload` and
   `systemctl enable house.service house-look.timer`, and with a bridge `hue-reader.service` too.
   For `offer` and `yes` three more files lie in `/usr/local/lib/house`: `gh`, root:root 0755 (the one of Debian 13 is
   too old, it does not know `attestation`), `roots.jsonl`, which `gh attestation trusted-root` writes, and
   `owner.keys` with one line: `owner namespaces="house-trust" ssh-ed25519 AAAA...`.
7. Install `house.nft` as `/etc/nftables/house.nft`, include that path from `nftables.conf`, run
   `nft -f /etc/nftables/house.nft`, and enable nftables. Do not flush the host's other tables.
8. Install `Caddyfile` as `/etc/caddy/Caddyfile`, make the certificate and key readable by caddy, and
   write these values into `/etc/caddy/house.env`:
   ```sh
   HOUSE_NAME=home.example.com
   HOUSE_CERTIFICATE=/etc/caddy/home.crt
   HOUSE_KEY=/etc/caddy/home.key
   ```
   The service reads them with `EnvironmentFile=/etc/caddy/house.env` below `[Service]`, in
   `systemctl edit caddy.service`.
9. Give the reader its bridge address in `systemctl edit hue-reader.service` (replace the example):
   ```ini
   [Service]
   IPAddressAllow=192.0.2.7
   ```
10. Choose a new 40-character lowercase hexadecimal NAME and verify both SHA-256 values yourself:
    ```sh
    python3 -I -B /usr/local/lib/house/deploy/house_release.py put NAME \
        programs.tar.gz PROGRAMS_SHA256 panel.tar.gz PANEL_SHA256
    ```
    The first `put` ends with 1 and names both commands for the next step. A successful later
    command has restarted the units and received 401 or 503 from the house (liveness only).
11. Make the book, once, with the selected program, and then start the units (without a bridge only the first one):
    ```sh
    sudo -u house /opt/house/now/house first /etc/house/settings.json
    systemctl start house.service hue-reader.service
    ```
    Then run `caddy validate --envfile /etc/caddy/house.env --config /etc/caddy/Caddyfile` and
    `systemctl restart caddy`; restart it for each new certificate or configuration.
    Use `shows` to inspect versions and `back` to reverse a release.
12. Two keys may speak to this machine from outside, and each one can say only its own few words (`by_key.py`). Install
    `openssh-server`, and install `house.sshd` as `/etc/ssh/sshd_config.d/00-house.conf`. The name matters: of two files
    there the first one counts, and some images bring one of their own. Write one line for each key into
    `/etc/ssh/house.keys`, root:root 0600. The one of the owner needs his finger, so its kind begins with `sk-`:
    ```text
    restrict,command="/usr/bin/python3 -I -B /usr/local/lib/house/deploy/by_key.py messenger" ssh-ed25519 AAAA...
    restrict,command="/usr/bin/python3 -I -B /usr/local/lib/house/deploy/by_key.py owner" sk-ssh-ed25519@... AAAA...
    ```
    `sshd -T` has to say `permitrootlogin forced-commands-only`, `passwordauthentication no` and
    `authorizedkeysfile /etc/ssh/house.keys`. Then run `systemctl restart ssh`. Try both keys with `shows`, and try that
    `ssh` without a word gets only a no.
13. Write into `/etc/house/owner.list` what belongs to the home and may change without a word, one path below `/etc` in
    each line, and a folder with a `/` at its end:
    ```text
    house/settings.json
    house/lamps.json
    house/home.json
    caddy/home.crt
    caddy/home.key
    ```
    Then say that this machine is right, and start the look:
    ```sh
    python3 -I -B /usr/local/lib/house/deploy/house_look.py installed
    systemctl start house-look.timer
    ```

## How a new version comes

1. The owner signs a `trust.json` with a key that he uses for nothing else:
   `ssh-keygen -Y sign -f KEY -n house-trust trust.json`. It says whom the house believes.
2. A messenger (`messenger/`) hands three kinds of parcels to `house_release.py offer`: this `trust.json`, the word of
   the auditor about the newest version, and the version itself. The user `house-looks` looks at each signature,
   without a network. What is right is kept, and **nothing of it runs.** A slow messenger holds up nobody.
3. `shows` says which version waits, with the whole command for it: `yes NUMBER CHECKSUM` asks everything once more,
   and then it does what `put` does.
4. **A number runs once.** It is on both disks before anything is switched. So a version that went back never comes
   again, and neither does one whose `yes` was stopped by a power cut. The way on is a greater number.
5. `back` goes to the version right before, when it was well here. The greatest number stays the same.

The counter lies in `/var/lib/house-last/counter.json` and in `/opt/house/counter.json`, and one of them is enough. When
neither can be read, nothing new is taken. Then look at the disks first. Take both files away only together with a new
`trust.json`, whose `begin` says from which number the machine goes on.

At each start something else writes the generation of the machine into `/run/house-release/generation`, one number. It
grows when the machine or its disks were put back to an earlier day. When it is not the one in the counter, or not
there, what runs goes on, but `yes` is refused, and so is `back` to a version that came with a `yes`, until the owner
signs a new `trust.json` with this generation in `begin`.

## When somebody has changed something

`house_look.py look` runs every five minutes and says what is not as the last command has left it, or not as the
machine was when somebody said `installed`: a file, a link, what runs, what systemd and the kernel have loaded, and
every file in `/etc` that is not in `owner.list`, also the two keys. It says too when a command does not come to a good
end, when no word about the newest version has come for three days, and when `trust.json` ends soon. **It repairs
nothing.** Each thing stands in the journal once as an alarm, and once more when it is over: `journalctl -u
house-look`. By hand, `python3 -I -B /usr/local/lib/house/deploy/house_look.py look` says all of it at once. After a
change that you have made on purpose, also after updates of Debian, say `installed` again.

## When a command did not come to a good end

`put`, `yes` and `back` leave the file `.undo` in `/opt/house` until they have seen how they end: the version
that was wanted runs and answers, or the one of before runs again and answers, or, when there was none, nothing runs
any more. When the settings name the reader (`readers` with its user, 491), it has to run too, under every version, also
when it had broken down before or its folder is empty. Only the settings can say that a house has no reader. Then the
reader never starts, neither by a release nor by a start of the machine, because its unit asks for the same settings.
Do not change the settings while a command is at work: it would not know what the units have read, and leaves `.undo`.
The file stays after a power cut or a `kill`, and also when neither version gives a sign of life or something cannot be
stopped. `shows` says so.

- **At the start of the machine** `house-settle.service` selects what was there before, and only then do both
  programs start. When another command is at work at that moment, it waits for it, 15 minutes at most. When it
  cannot do its work, both programs stay off, and the alarm says `house-settle stays down.`
- **Every later command but `shows` and `offer`** does the same first. It goes on only when that version runs and has
  given a sign of life, and until then it refuses. So look first why the version of before is silent.
- **When you know that it will stay silent,** and the way on is another version, `--although-silent` lets one `put`,
  `yes` or `back` go on all the same. `.undo` stays until that command has seen its own end.
- **When `.undo` does not fit** what lies there, nothing is changed. Then look at `now`, `before` and the
  folders yourself, and take `.undo` away only when `now` leads to the version that you want.

## When something stays down

Read `journalctl -p crit -t house-down` and the status and journals of both units. Check both mounts,
settings, bridge files and the bridge-address drop-in. `systemctl reset-failed house.service
hue-reader.service` clears the ten-minute start limit only after the cause is fixed. For a bad
release, run `house_release.py back`; otherwise restart the repaired units and watch the API again.
