#!/bin/bash
# Installs the web server that the trials use, the same one for each workflow. Its version and its checksum stand only here.
set -euo pipefail
archive="$RUNNER_TEMP/caddy_2.11.9_linux_amd64.tar.gz"
curl --fail --location --silent --show-error --connect-timeout 20 --max-time 300 --output "$archive" \
  "https://github.com/caddyserver/caddy/releases/download/v2.11.9/caddy_2.11.9_linux_amd64.tar.gz"
printf '%s  %s\n' 5b8cb7faf8726a2028ad96a66e54e6e81e8f361bc6175e5d22bbd997cc5177fb "$archive" | sha256sum --check --strict
tar -xzf "$archive" -C "$RUNNER_TEMP" caddy
sudo install -m 0755 "$RUNNER_TEMP/caddy" /usr/local/bin/caddy
/usr/local/bin/caddy version
sha256sum /usr/local/bin/caddy
