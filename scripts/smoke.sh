#!/usr/bin/env bash
# End-to-end check against a running Yavka.
#   scripts/smoke.sh [base-url]     (default: the test sandbox on :8471)
# Grows with every phase.
set -euo pipefail

BASE="${1:-http://127.0.0.1:8471}"
pass=0
ok() { pass=$((pass + 1)); printf '  ok   %s\n' "$1"; }
fail() { printf '  FAIL %s\n' "$1" >&2; exit 1; }

# fetch <path> -> sets CODE, BODY, HEAD
fetch() {
  local tmp; tmp=$(mktemp)
  HEAD=$(curl -s -D - -o "$tmp" -w '' "$BASE$1" | tr -d '\r')
  CODE=$(printf '%s\n' "$HEAD" | awk 'NR==1{print $2}')
  BODY=$(cat "$tmp"); rm -f "$tmp"
}
has_header() { printf '%s\n' "$HEAD" | grep -qi "^$1: ${2:-}"; }

echo "Yavka smoke test against $BASE"
for _ in $(seq 1 60); do curl -sf -o /dev/null "$BASE/api/health" && break; sleep 1; done
curl -sf -o /dev/null "$BASE/api/health" || fail "no Yavka answering at $BASE after 60 s"

# --- health ---------------------------------------------------------------
fetch /api/health
[ "$CODE" = 200 ] || fail "health answers 200 (got $CODE)"
echo "$BODY" | grep -q '"status":"ok"' || fail "health says ok: $BODY"
echo "$BODY" | grep -Eq '"version":"[0-9]+\.[0-9]+\.[0-9]+' || fail "health has a version: $BODY"
has_header content-type application/json || fail "health is JSON"
ok "health is ok and reports the version"

# --- API errors are JSON, never the web app --------------------------------
fetch /api/does-not-exist
[ "$CODE" = 404 ] || fail "unknown API path is 404 (got $CODE)"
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
ok "security headers on the API and the page"

# --- the web app --------------------------------------------------------------
fetch /
[ "$CODE" = 200 ] || fail "home page answers 200 (got $CODE)"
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

# --- nothing outside the web folder ------------------------------------------
for path in /../Cargo.toml /..%2fCargo.toml /%2e%2e/%2e%2e/etc/passwd; do
  fetch "$path"
  echo "$BODY" | grep -q 'workspace\|root:' && fail "path traversal: $path"
done
ok "path traversal stays inside the web folder"

echo "All $pass checks passed."
