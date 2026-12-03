#!/usr/bin/env bash
# A demo Yavka in Docker, with a made-up lab, for screenshots and trying it out.
#
#   python scripts/fake-apps.py 2400 &        # the apps the widgets read
#   docker build -f deploy/Dockerfile -t yavka:dev .
#   bash scripts/demo/run.sh                  # then open http://127.0.0.1:8473
#
# Setup code: DEMO-CODE-1234. Everything lives in data-demo/ (gitignored);
# run it again to start over. Stop it with: docker rm -f yavka-demo
set -euo pipefail
cd "$(dirname "$0")/../.."

IMAGE="${IMAGE:-yavka:dev}"
PORT="${PORT:-8473}"
# How the container reaches the fake apps on this machine.
FAKE="${FAKE:-http://host.docker.internal:2400}"

docker rm -f yavka-demo >/dev/null 2>&1 || true
rm -rf data-demo
mkdir -p data-demo/config data-demo/data
sed "s#\${FAKE}#$FAKE#g" scripts/demo/config.yml > data-demo/config/config.yml
chmod -R a+rwX data-demo

docker run -d --name yavka-demo \
  -p "127.0.0.1:$PORT:8470" \
  --add-host host.docker.internal:host-gateway \
  -v "$PWD/data-demo/config:/config" \
  -v "$PWD/data-demo/data:/data" \
  -e YAVKA_SETUP_CODE=DEMO-CODE-1234 \
  -e TZ=Europe/London \
  -e JELLYFIN_KEY=jellyfin-key -e SONARR_KEY=sonarr-key -e RADARR_KEY=radarr-key \
  -e PIHOLE_PASSWORD=pihole-pass -e PROXMOX_KEY='root@pam!yavka=proxmox-secret' \
  -e TRUENAS_KEY=truenas-key -e PORTAINER_KEY=portainer-key -e HASS_KEY=hass-token \
  "$IMAGE" >/dev/null
echo "Demo on http://127.0.0.1:$PORT (setup code DEMO-CODE-1234)"
