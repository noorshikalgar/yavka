#!/usr/bin/env bash
# End-to-end check against a running Yavka with an EMPTY data folder.
#   scripts/smoke.sh [base-url]     (default: the test sandbox on :8471)
# The server must be started with YAVKA_SETUP_CODE=$SMOKE_CODE
# (scripts/reset-test.sh wipes the sandbox). Grows with every phase.
set -euo pipefail

BASE="${1:-http://127.0.0.1:8471}"
SETUP_CODE="${SMOKE_CODE:-SMOKE-TEST-CODE}"
# The server's config folder, if this machine can write to it (the sandbox's by default).
CONFIG_DIR="${CONFIG_DIR-$(dirname "$0")/../data-test/config}"
PASS='blue tram at dusk'
WORK="$(mktemp -d)"
JAR="$WORK/admin.jar"
trap 'rm -rf "$WORK"' EXIT
pass=0
ok() { pass=$((pass + 1)); printf '  ok   %s\n' "$1"; }
fail() { printf '  FAIL %s\n' "$1" >&2; exit 1; }

# req <method> <path> [json] [extra curl args...] -> sets CODE, BODY, HEAD (uses the admin cookie jar)
req() {
  local method=$1 path=$2 body=${3:-}; shift $(( $# < 3 ? $# : 3 ))
  local tmp; tmp=$(mktemp)
  local args=(-s -D - -o "$tmp" -X "$method" -b "$JAR" -c "$JAR")
  [ -n "$body" ] && args+=(-H 'content-type: application/json' --data "$body")
  HEAD=$(curl "${args[@]}" "$@" "$BASE$path" | tr -d '\r')
  CODE=$(printf '%s\n' "$HEAD" | awk 'NR==1{print $2}')
  BODY=$(cat "$tmp"); rm -f "$tmp"
}
fetch() { req GET "$1"; }
has_header() { printf '%s\n' "$HEAD" | grep -qi "^$1: ${2:-}"; }
# jq_py <python expression>: evaluates it with the JSON answer as `d`. In a
# dashboard, `d` leaves out tiles from Docker labels (a sandbox may have
# Docker discovery on); `raw` has everything.
jq_py() {
  python -c "
import sys, json
raw = json.load(sys.stdin)
d = raw
if isinstance(raw, dict) and isinstance(raw.get('groups'), list):
    d = dict(raw)
    d['groups'] = [g for g in ({**g, 'services': [s for s in g['services'] if not s.get('container')]} for g in raw['groups']) if g['services']]
print(eval(sys.argv[1]))" "$1"
}
wait_for() { # wait_for <python expression on the dashboard> <label>
  for _ in $(seq 1 20); do
    fetch /api/dashboard
    [ "$(echo "$BODY" | jq_py "$1")" = True ] && return 0
    sleep 0.5
  done
  fail "$2: $BODY"
}
expect() { [ "$CODE" = "$1" ] || fail "$2 (wanted HTTP $1, got $CODE: $BODY)"; }

echo "Yavka smoke test against $BASE"
for _ in $(seq 1 60); do curl -sf -o /dev/null "$BASE/api/health" && break; sleep 1; done
curl -sf -o /dev/null "$BASE/api/health" || fail "no Yavka answering at $BASE after 60 s"

# --- health ---------------------------------------------------------------
fetch /api/health
expect 200 "health answers"
echo "$BODY" | grep -q '"status":"ok"' || fail "health says ok: $BODY"
echo "$BODY" | grep -Eq '"version":"[0-9]+\.[0-9]+\.[0-9]+' || fail "health has a version: $BODY"
has_header content-type application/json || fail "health is JSON"
ok "health is ok and reports the version"

# --- API errors are JSON, never the web app --------------------------------
fetch /api/does-not-exist
expect 404 "unknown API path"
echo "$BODY" | grep -q '"error":"not_found"' || fail "unknown API path answers JSON: $BODY"
ok "unknown API paths answer 404 JSON"

# --- security headers on API and page --------------------------------------
for path in /api/health /; do
  fetch "$path"
  has_header x-content-type-options nosniff || fail "$path: nosniff"
  has_header x-frame-options DENY || fail "$path: x-frame-options"
  has_header referrer-policy no-referrer || fail "$path: referrer-policy"
  printf '%s\n' "$HEAD" | grep -qi "^content-security-policy: .*frame-ancestors 'none'" || fail "$path: CSP header"
  has_header permissions-policy || fail "$path: permissions-policy"
done
fetch /api/health
has_header cache-control no-store || fail "API answers are not cached"
ok "security headers on the API and the page"

# --- the web app --------------------------------------------------------------
fetch /
expect 200 "home page"
echo "$BODY" | grep -q '<title>Yavka</title>' || fail "home page is Yavka"
echo "$BODY" | grep -q 'http-equiv="content-security-policy"' || fail "page carries its CSP meta tag"
echo "$BODY" | grep -q "script-src 'self'" || fail "CSP allows only own scripts"
ok "home page is served with a strict CSP"

fetch /some/client/route
[ "$CODE" = 200 ] && echo "$BODY" | grep -q '<title>Yavka</title>' || fail "client routes fall back to index.html"
ok "client-side routes fall back to the app"

fetch /theme.js
[ "$CODE" = 200 ] && echo "$BODY" | grep -q "yavka.theme" || fail "theme.js is served"
ok "static assets are served"

fetch /manifest.webmanifest
[ "$CODE" = 200 ] && echo "$HEAD" | grep -qi 'content-type: application/manifest+json' || fail "the web app manifest is served: $HEAD"
[ "$(echo "$BODY" | jq_py "d['start_url'] == '/' and len(d['icons']) >= 3")" = True ] || fail "the manifest lists its icons"
fetch /service-worker.js
[ "$CODE" = 200 ] && echo "$HEAD" | grep -qi 'cache-control: no-cache' || fail "the service worker is served and revalidated: $HEAD"
echo "$BODY" | grep -q "/api/" || fail "the service worker leaves /api alone"
fetch /icons/icon-192.png
[ "$CODE" = 200 ] || fail "app icons are served"
ok "it installs as an app: manifest, icons and service worker"

for path in /../Cargo.toml /..%2fCargo.toml /%2e%2e/%2e%2e/etc/passwd; do
  fetch "$path"
  echo "$BODY" | grep -q 'workspace\|root:' && fail "path traversal: $path"
done
ok "path traversal stays inside the web folder"

# --- guards -----------------------------------------------------------------
req GET /api/health "" -H 'Host: rebind.attacker.example'
expect 421 "a foreign host name is refused"
echo "$BODY" | grep -q YAVKA_ALLOWED_HOSTS || fail "the refusal explains the fix"
ok "foreign host names are refused (DNS rebinding)"

# --- first-run setup ----------------------------------------------------------
fetch /api/setup
echo "$BODY" | grep -q '"needs_setup":true' || fail "server must be fresh: run scripts/reset-test.sh ($BODY)"
fetch /api/auth/me
expect 401 "not signed in yet"
ok "a fresh server needs setup and has no session"

req POST /api/setup '{"setup_code":"WRONG-CODE","username":"asha","password":"blue tram at dusk"}'
expect 403 "setup refuses a wrong code"
req POST /api/setup "{\"setup_code\":\"$SETUP_CODE\",\"username\":\"asha\",\"password\":\"short\"}"
expect 400 "setup refuses a weak password"
req POST /api/setup "{\"setup_code\":\"$SETUP_CODE\",\"username\":\"asha\",\"password\":\"$PASS\"}" -H 'Origin: https://evil.example.com'
expect 403 "setup from another site is refused"
ok "setup checks the code, the password and the origin"

req POST /api/setup "{\"setup_code\":\"$SETUP_CODE\",\"username\":\"Asha\",\"password\":\"$PASS\"}"
expect 201 "setup creates the admin"
printf '%s\n' "$HEAD" | grep -i '^set-cookie: yavka_session=' | grep -qi 'httponly' || fail "session cookie is HttpOnly"
printf '%s\n' "$HEAD" | grep -i '^set-cookie: yavka_session=' | grep -qi 'samesite=strict' || fail "session cookie is SameSite=Strict"
fetch /api/auth/me
expect 200 "setup signs the admin in"
echo "$BODY" | grep -q '"username":"asha"' || fail "me is asha: $BODY"
ok "setup creates the admin and signs them in"

req POST /api/setup "{\"setup_code\":\"$SETUP_CODE\",\"username\":\"eve\",\"password\":\"$PASS\"}"
expect 409 "a second setup is refused"
ok "setup can only happen once"

# --- sign in and out ----------------------------------------------------------
req POST /api/auth/logout '{}'
expect 204 "sign out"
fetch /api/auth/me
expect 401 "signed out"
req POST /api/auth/login '{"username":"asha","password":"not it at all"}'
expect 400 "wrong password"
req POST /api/auth/login "{\"username\":\"asha\",\"password\":\"$PASS\"}"
expect 200 "sign in"
fetch /api/auth/me
expect 200 "signed in again"
ok "sign out, a wrong password, and sign in"

req POST /api/auth/password '{"current_password":"blue tram at dusk","new_password":"green lamp in fog"}'
expect 200 "change password"
req POST /api/auth/password '{"current_password":"green lamp in fog","new_password":"blue tram at dusk"}'
expect 200 "change it back"
ok "the password can be changed"

# --- the lab config ---------------------------------------------------------

curl -s -o /dev/null -w '%{http_code}' "$BASE/api/dashboard" | grep -q 401 || fail "the dashboard needs a session"
fetch /api/dashboard
expect 200 "dashboard"
[ "$(echo "$BODY" | jq_py "d['title']")" = "My lab" ] || fail "the starter config is loaded: $BODY"
[ "$(echo "$BODY" | jq_py "len(d['config']['errors'])")" = 0 ] || fail "the starter config has no errors: $BODY"
ok "the dashboard needs a session and starts from the starter config"

# With the config folder at hand (the sandbox, or a folder mounted as /config),
# check that a config split into files loads, reloads and reports mistakes.
if [ -n "$CONFIG_DIR" ] && [ -d "$CONFIG_DIR" ]; then
  [ -f "$CONFIG_DIR/config.yml" ] && [ -f "$CONFIG_DIR/config.schema.json" ] || fail "starter config and schema were written to $CONFIG_DIR"
  mkdir -p "$CONFIG_DIR/lab"
  printf 'groups:\n  - name: Media\n    services:\n      - {name: Jellyfin, url: "http://media.lan:8096"}\n' > "$CONFIG_DIR/lab/media.yaml"
  printf 'groups:\n  - name: Media\n    services:\n      - {name: Sonarr, url: "http://media.lan:8989", tags: [tv]}\n' > "$CONFIG_DIR/lab/arr.yaml"
  printf 'title: Smoke lab\ninclude: ["lab/*.yaml"]\nbookmarks:\n  - {name: Router, url: "http://192.168.1.1"}\n' > "$CONFIG_DIR/config.yml"
  wait_for "d['title'] == 'Smoke lab' and len(d['groups']) == 1 and len(d['groups'][0]['services']) == 2 and d['config']['files'] == 3" "a split config reloads and merges"
  ok "a config split into files reloads within seconds and merges groups"

  printf 'groups:\n  - name: Media\n    services:\n      - {name: Sonarr, url: "javascript:alert(1)"}\n' > "$CONFIG_DIR/lab/arr.yaml"
  wait_for "len(d['config']['errors']) == 1 and d['config']['errors'][0]['file'] == 'lab/arr.yaml' and d['config']['errors'][0]['line'] == 4" "a bad address is reported with file and line"
  [ "$(echo "$BODY" | jq_py "len(d['groups'][0]['services'])")" = 2 ] || fail "the last good version is kept"
  ok "a mistake is reported with its file and line; the last good version stays"

  printf 'include: ["../*.yaml"]\n' > "$CONFIG_DIR/config.yml"
  wait_for "'outside the config folder' in d['config']['errors'][0]['message']" "includes cannot leave the folder"
  ok "includes cannot reach outside the config folder"
  printf 'title: Smoke lab\ninclude: ["lab/*.yaml"]\n' > "$CONFIG_DIR/config.yml"
  rm -f "$CONFIG_DIR/lab/arr.yaml"
else
  echo "  --   (set CONFIG_DIR to the server's config folder to test reloading)"
fi

# --- health checks -----------------------------------------------------------
curl -s -o /dev/null -w '%{http_code}' "$BASE/api/status" | grep -q 401 || fail "status needs a session"
curl -s -o /dev/null -w '%{http_code}' "$BASE/api/stream" | grep -q 401 || fail "the live stream needs a session"
fetch /api/status
expect 200 "status"
ok "health status and the live stream need a session"

stream=$(curl -s -N --max-time 2 -b "$JAR" "$BASE/api/stream" || true)
echo "$stream" | grep -q "event: hello" || fail "the live stream says hello: $stream"
ok "the live stream opens"

if [ -n "$CONFIG_DIR" ] && [ -d "$CONFIG_DIR" ]; then
  # The server checks itself (SELF_URL as the server sees it) and a closed port.
  SELF="${SELF_URL:-$BASE/api/health}"
  printf 'title: Smoke lab\ngroups:\n  - name: Checks\n    services:\n      - {name: Self, url: "%s", check: {keyword: "\\"status\\":\\"ok\\""}}\n      - {name: Closed, url: "http://127.0.0.1:1/", check: {type: tcp, url: "127.0.0.1:1", timeout: 1s}}\n      - {name: Plain, url: "http://plain.lan/", check: false}\n' "$SELF" > "$CONFIG_DIR/config.yml"
  rm -rf "$CONFIG_DIR/lab"
  wait_for "d['title'] == 'Smoke lab' and len(d['groups'][0]['services']) == 3" "the check config loads"
  [ "$(echo "$BODY" | jq_py "[s['checked'] for s in d['groups'][0]['services']]")" = "[True, True, False]" ] || fail "checked flags: $BODY"

  req POST /api/services/checks/self/check '{}'
  expect 200 "check now"
  [ "$(echo "$BODY" | jq_py "d['state'] + ' ' + str(d['code'])")" = "up 200" ] || fail "the server is up by its own check: $BODY"
  [ "$(echo "$BODY" | jq_py "len(d['history'])")" = 48 ] || fail "48 history buckets: $BODY"
  ok "a keyword check of a live service is up, with history"

  req POST /api/services/checks/closed/check '{}'
  req POST /api/services/checks/closed/check '{}'
  [ "$(echo "$BODY" | jq_py "d['state']")" = down ] || fail "a closed port is down after two failures: $BODY"
  echo "$BODY" | jq_py "d['error']" | grep -Eq "refused|No answer" || fail "the failure is explained: $BODY"
  fetch "/api/events?limit=10"
  echo "$BODY" | grep -q "Closed stopped answering" || fail "going down is in the activity: $BODY"
  ok "a closed port goes down after two failures, explained and in the activity"

  req POST /api/services/checks/plain/check '{}'
  expect 400 "an unchecked service cannot be checked"
  ok "services with check: false are not checked"
fi

# --- the host panel -----------------------------------------------------------
curl -s -o /dev/null -w '%{http_code}' "$BASE/api/host" | grep -q 401 || fail "host stats need a session"
fetch /api/host
expect 200 "host stats"
if [ "${EXPECT_HOST:-}" = 1 ]; then
  [ "$(echo "$BODY" | jq_py "d['available'] and d['memory']['total'] > 0 and d['cpu']['cores'] > 0 and len(d['disks']) >= 1")" = True ] \
    || fail "host stats are read on Linux: $BODY"
  for _ in $(seq 1 15); do
    fetch /api/host
    [ "$(echo "$BODY" | jq_py "d['cpu']['pct'] is not None")" = True ] && break
    sleep 1
  done
  [ "$(echo "$BODY" | jq_py "d['cpu']['pct'] is not None and 0 <= d['cpu']['pct'] <= 100")" = True ] || fail "CPU use after two samples: $BODY"
  [ "$(echo "$BODY" | jq_py "d['disks'][0]['error'] is None and d['disks'][0]['total'] > 0")" = True ] || fail "the data disk is read: $BODY"
  if [ "${EXPECT_HOST_NET:-}" = 1 ]; then
    [ "$(echo "$BODY" | jq_py "d['network']['host_view'] is True")" = True ] || fail "the host's network with /host/proc: $BODY"
  fi
  ok "host stats: CPU, memory, disk and network are read"
else
  [ "$(echo "$BODY" | jq_py "d['available'] or bool(d['reason'])")" = True ] || fail "host stats or a reason: $BODY"
  ok "host stats answer, or say why there are none"
fi

curl -s -o /dev/null -w '%{http_code}' "$BASE/api/docker" | grep -q 401 || fail "Docker discovery needs a session"
fetch /api/docker
expect 200 "Docker discovery"
if [ "${EXPECT_DOCKER:-}" = 1 ]; then
  for _ in $(seq 1 15); do
    fetch /api/docker
    [ "$(echo "$BODY" | jq_py "d['connected']")" = True ] && break
    sleep 1
  done
  [ "$(echo "$BODY" | jq_py "d['enabled'] and d['connected'] and d['containers'] > 0 and d['error'] is None")" = True ] \
    || fail "Docker discovery reads the containers: $BODY"
  if [ -n "${EXPECT_LABELLED:-}" ]; then
    fetch /api/dashboard
    [ "$(echo "$BODY" | jq_py "any(s.get('container') == '$EXPECT_LABELLED' for g in raw['groups'] for s in g['services'])")" = True ] \
      || fail "the container $EXPECT_LABELLED has a tile from its labels: $BODY"
  fi
  ok "Docker discovery reads containers and makes tiles from labels"
else
  [ "$(echo "$BODY" | jq_py "'enabled' in d and 'suggestions' in d")" = True ] || fail "Docker discovery says whether it is on: $BODY"
  ok "Docker discovery says whether it is on"
fi

# --- widgets ----------------------------------------------------------------
[ "$(curl -s -o /dev/null -w '%{http_code}' "$BASE/api/widgets")" = 401 ] || fail "widgets need a session"
fetch /api/widgets
expect 200 "widgets answer"
[ "$(echo "$BODY" | jq_py "isinstance(d['widgets'], list)")" = True ] || fail "widgets are a list: $BODY"
ok "widgets need a session and answer"

# --- config editor --------------------------------------------------------
[ "$(curl -s -o /dev/null -w '%{http_code}' "$BASE/api/config")" = 401 ] || fail "the config editor needs a session"
fetch /api/config
expect 200 "the config editor lists the files"
[ "$(echo "$BODY" | jq_py "d['main'] == 'config.yml' and d['files'][0]['path'] == 'config.yml'")" = True ] || fail "the main file is listed: $BODY"
fetch '/api/config/file?path=config.yml'
expect 200 "the main file opens"
ORIG="$WORK/orig.json"; echo "$BODY" > "$ORIG"
HASH=$(echo "$BODY" | jq_py "d['hash']")
# body <python expression on the original text as t> <hash> -> a save request
body() { python -c "import json,sys; t=json.load(open(sys.argv[1]))['text']; print(json.dumps({'path':'config.yml','text':eval(sys.argv[2]),'hash':sys.argv[3]}))" "$ORIG" "$1" "$2"; }
req POST /api/config/check "$(body "t + '\n# checked by the smoke test\n'" "")"
expect 200 "a change can be checked"
[ "$(echo "$BODY" | jq_py "d['errors'] == [] and d['summary'] is not None")" = True ] || fail "the check counts the services: $BODY"
req PUT /api/config/file "$(body "'groups: [{name: A, services: [{name: B, url: \"nope\"}]}]\n'" "$HASH")"
expect 422 "a broken config is not saved"
req PUT /api/config/file '{"path":"../yavka.db","text":"x","hash":""}'
expect 400 "only the config's own files can be written"
req PUT /api/config/file "$(body "t + '\n# saved by the smoke test\n'" "$HASH")"
expect 200 "a good change is saved"
NEW=$(echo "$BODY" | jq_py "d['hash']")
req PUT /api/config/file "$(body "t" "$HASH")"
expect 409 "a save over a newer version is refused"
fetch '/api/config/backups?path=config.yml'
[ "$(echo "$BODY" | jq_py "len(d['backups']) >= 1")" = True ] || fail "the old text is kept as a backup: $BODY"
req PUT /api/config/file "$(body "t" "$NEW")"
expect 200 "the original config is put back"
ok "the config editor checks, saves with a backup, and refuses conflicts and broken configs"

# --- brute force (last: it locks this IP out for a while) --------------------
codes=""
for _ in 1 2 3 4 5 6 7; do
  req POST /api/auth/login '{"username":"nobody","password":"guess guess guess"}'
  codes="$codes $CODE"
done
[ "$CODE" = 429 ] || fail "repeated failures are locked out:$codes"
has_header retry-after || fail "a lockout says how long to wait"
ok "brute force is locked out with Retry-After"

echo "All $pass checks passed."
