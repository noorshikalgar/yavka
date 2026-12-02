#!/usr/bin/env bash
# End-to-end check against a running Yavka with an EMPTY data folder.
#   scripts/smoke.sh [base-url]     (default: the test sandbox on :8471)
# The server must be started with YAVKA_SETUP_CODE=$SMOKE_CODE
# (scripts/reset-test.sh wipes the sandbox). Grows with every phase.
set -euo pipefail

BASE="${1:-http://127.0.0.1:8471}"
SETUP_CODE="${SMOKE_CODE:-SMOKE-TEST-CODE}"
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
