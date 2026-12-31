# First installation

Run these steps as root on Debian 13. Install nftables, Python 3.12 and Caddy 2.11.9 or a newer 2.11 first; older
ones have known holes. The Caddy package must create its `caddy` user. Create the two mount points, add their mounts to
`fstab`, mount them, and check them with `findmnt` before continuing.

1. Install `house.sysusers` as `/etc/sysusers.d/house.conf` and run `systemd-sysusers`.
   Run `id -u house` and `id -u hue-reader`, then `getent group house-readers`; stop unless the
   values are 490, 491 and 480 respectively.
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
6. Install `deploy/house_release.py` and `security/run_program.py` below `/usr/local/lib/house`, in folders
   with the same names, both root:root 0644. Install all four service files in `/etc/systemd/system`, then
   run `systemctl daemon-reload` and `systemctl enable house.service`, and with a bridge `hue-reader.service` too.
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
    python3 /usr/local/lib/house/deploy/house_release.py put NAME programs.tar.gz PROGRAMS_SHA256 panel.tar.gz PANEL_SHA256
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
    `take` reads what the job sends, and `shows` writes the first number down.
    Use `shows` to inspect versions and `back` to reverse a release.

## When a command did not come to a good end

`put`, `take` and `back` leave the file `.undo` in `/opt/house` until they have seen how they end: the version that
was wanted runs and answers, or the one of before runs again and answers, or, when there was none, nothing runs any
more. When the settings name the reader (`readers` with its user, 491), it has to run too, under every version, also
when it had broken down before or its folder is empty. Only the settings can say that a house has no reader. Then the
reader never starts, neither by a release nor by a start of the machine, because its unit asks for the same settings.
Do not change the settings while a command is at work: it would not know what the units have read, and leaves `.undo`.
The file stays after a power cut or a `kill`, and also when neither version gives a sign of life or something cannot be
stopped. `shows` says so.

- **At the start of the machine** `house-settle.service` selects what was there before, and only then do both
  programs start. When another command is at work at that moment, it waits for it, 15 minutes at most. When it
  cannot do its work, both programs stay off, and the alarm says `house-settle stays down.`
- **Every later command but `shows`** does the same first. It goes on only when that version runs and has given a
  sign of life, and until then it refuses. So look first why the version of before is silent.
- **When you know that it will stay silent,** and the way on is another version, `--although-silent` lets one `put`,
  `take` or `back` go on all the same. `.undo` stays until that command has seen its own end.
- **When `.undo` does not fit** what lies there, nothing is changed. Then look at `now`, `before` and the
  folders yourself, and take `.undo` away only when `now` leads to the version that you want.

## When something stays down

Read `journalctl -p crit -t house-down` and the status and journals of both units. Check both mounts,
settings, bridge files and the bridge-address drop-in. `systemctl reset-failed house.service
hue-reader.service` clears the ten-minute start limit only after the cause is fixed. For a bad
release, run `house_release.py back`; otherwise restart the repaired units and watch the API again.
