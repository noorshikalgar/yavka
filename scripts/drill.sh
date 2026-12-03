#!/usr/bin/env bash
# Backup and restore drill, on a real container:
#   1. run Yavka, set it up, give it a config, let checks build some history;
#   2. back up while it runs, and copy the backup off the volumes;
#   3. destroy the container AND its volumes;
#   4. restore into fresh volumes from a one-off container;
#   5. start again and prove nothing was lost: same admin password, same
#      config, same history.
#
#   docker build -f deploy/Dockerfile -t yavka:dev .
#   bash scripts/drill.sh            # IMAGE=... PORT=... to change
#
# Uses the volumes yavka-drill-config and yavka-drill-data and the folder
# data-drill/ (gitignored); all are removed at the start and at the end.
set -euo pipefail
cd "$(dirname "$0")/.."
export MSYS_NO_PATHCONV=1 # Git Bash on Windows: leave container paths alone

IMAGE="${IMAGE:-yavka:dev}"
PORT="${PORT:-8475}"
BASE="http://127.0.0.1:$PORT"
NAME=yavka-drill
VOLS=(-v yavka-drill-config:/config -v yavka-drill-data:/data)
PASS='drill password at dawn'
HOSTDIR="$PWD/data-drill"
# The folder as Docker on this machine wants it (C:/... under Git Bash).
DOCKERDIR="$( (cd "$PWD" && pwd -W 2>/dev/null) || pwd)/data-drill"

step() { printf '\n== %s\n' "$*"; }
ok() { printf '  ok   %s\n' "$*"; }
fail() { printf '  FAIL %s\n' "$*"; exit 1; }
py() { python -c "import json,sys; d=json.load(sys.stdin); print($1)" | tr -d '\r'; }
clean() {
  docker rm -f "$NAME" >/dev/null 2>&1 || true
  docker volume rm yavka-drill-config yavka-drill-data >/dev/null 2>&1 || true
  rm -rf "$HOSTDIR"
}
up() {
  docker run -d --name "$NAME" -p "127.0.0.1:$PORT:8470" "${VOLS[@]}" -e YAVKA_SETUP_CODE=DRILL-CODE-1234 "$IMAGE" >/dev/null
  for _ in $(seq 1 50); do curl -sf "$BASE/api/health" >/dev/null && return 0; sleep 0.2; done
  docker logs "$NAME"; fail "Yavka did not start"
}
api() { curl -s -b "$JAR" -c "$JAR" -H 'content-type: application/json' "$@"; }

clean
mkdir -p "$HOSTDIR"
# A relative path: with path conversion off, Windows curl cannot reach /tmp.
JAR=data-drill/cookies.txt
: > "$JAR"

step "1. A lab with some history"
up
api -X POST "$BASE/api/setup" -d "{\"setup_code\":\"DRILL-CODE-1234\",\"username\":\"asha\",\"password\":\"$PASS\"}" | grep -q '"is_admin":true' || fail "setup"
ok "admin asha set up"
CONFIG='title: Drill lab
groups:
  - name: Checks
    services:
      - {name: Self, url: "http://127.0.0.1:8470/api/health"}
      - {name: Gone, url: "http://127.0.0.1:9/"}
bookmarks:
  - {name: Router, url: "http://192.168.1.1"}
'
HASH="$(api "$BASE/api/config/file?path=config.yml" | py 'd["hash"]')"
BODY="$(python -c 'import json,sys; print(json.dumps({"path":"config.yml","text":sys.argv[1],"hash":sys.argv[2]}))' "$CONFIG" "$HASH")"
api -X PUT "$BASE/api/config/file" -d "$BODY" | grep -q '"hash"' || fail "saving the config"
ok "config saved through the editor (so there is a config backup in the database too)"
for _ in $(seq 1 40); do
  [ "$(api "$BASE/api/status" | py 'sum(1 for s in d["services"] if s["state"] in ("up","down"))')" = 2 ] && break; sleep 0.5
done
api -X POST "$BASE/api/services/checks/self" >/dev/null; api -X POST "$BASE/api/services/checks/gone" >/dev/null; sleep 1
EVENTS_BEFORE="$(api "$BASE/api/events?limit=100" | py 'len(d["events"])')"
CHECKS_BEFORE="$(api "$BASE/api/status" | py 'sorted((s["id"], s["state"]) for s in d["services"])')"
CFGBACKUPS_BEFORE="$(api "$BASE/api/config/backups?path=config.yml" | py 'len(d["backups"])')"
[ "$EVENTS_BEFORE" -gt 0 ] || fail "no activity yet"
ok "$EVENTS_BEFORE activity events, $CFGBACKUPS_BEFORE config backup(s), checks: $CHECKS_BEFORE"

step "2. Back up while it runs, and take the backup off the machine"
OUT="$(docker exec "$NAME" /yavka backup)"
echo "  $OUT"
INSIDE="${OUT#Backed up to }"
SNAP="$(basename "$INSIDE")"
docker cp "$NAME:$INSIDE" "data-drill/$SNAP"
[ -f "$HOSTDIR/$SNAP/yavka.db" ] && [ -f "$HOSTDIR/$SNAP/config/config.yml" ] || fail "the backup has the database and the config"
ok "backup copied out: $(du -sh "$HOSTDIR/$SNAP" | cut -f1) in data-drill/$SNAP"
docker exec "$NAME" /yavka restore "$INSIDE" >/dev/null 2>&1 && fail "restore must refuse while Yavka runs"
ok "restore refuses to run while Yavka is running"

step "3. Disaster: the container and both volumes are gone"
docker rm -f "$NAME" >/dev/null
docker volume rm yavka-drill-config yavka-drill-data >/dev/null
docker volume ls -q | grep -q '^yavka-drill' && fail "volumes still there"
ok "container and volumes removed"

step "4. Restore into fresh volumes, from a one-off container"
docker run --rm "${VOLS[@]}" -v "$DOCKERDIR:/backup:ro" --entrypoint /yavka "$IMAGE" restore "/backup/$SNAP" | sed 's/^/  /'

step "5. Start again: is everything back?"
: > "$JAR"
up
api -X POST "$BASE/api/auth/login" -d "{\"username\":\"asha\",\"password\":\"$PASS\"}" | grep -q '"username":"asha"' || fail "the old password signs in"
ok "the old admin password signs in (no new setup asked for)"
[ "$(api "$BASE/api/setup" | py 'd.get("needs_setup")')" = False ] || fail "setup is not asked again"
ok "no setup asked for"
GOT="$(api "$BASE/api/config/file?path=config.yml" | py 'd["text"]')"
python -c "import sys; sys.exit(sys.argv[1].strip() != sys.argv[2].strip())" "$GOT" "$CONFIG" || fail "config differs: $GOT"
ok "config.yml is the same"
EVENTS_AFTER="$(api "$BASE/api/events?limit=100" | py 'len(d["events"])')"
[ "$EVENTS_AFTER" -ge "$EVENTS_BEFORE" ] || fail "activity lost: $EVENTS_AFTER < $EVENTS_BEFORE"
ok "activity history kept ($EVENTS_AFTER events, was $EVENTS_BEFORE)"
CFGBACKUPS_AFTER="$(api "$BASE/api/config/backups?path=config.yml" | py 'len(d["backups"])')"
[ "$CFGBACKUPS_AFTER" -ge "$CFGBACKUPS_BEFORE" ] || fail "config backups lost"
ok "config editor backups kept ($CFGBACKUPS_AFTER)"
UPTIME="$(api "$BASE/api/status" | py '[s["uptime_7d"] for s in d["services"] if s["id"]=="checks/self"][0]')"
[ "$UPTIME" != None ] || fail "check history lost"
ok "check history kept (Self: $UPTIME% over 7 days)"

step "Done"
clean
echo "Drill passed: backed up live, lost everything, restored, nothing missing."
