"""An attacker's look at a running Yavka: what can someone do without the
right to? Every check here is something a real attacker would try.

    python scripts/attack.py http://127.0.0.1:8471 --user asha --password '...'
        [--viewer-db data-test/yavka.db]   # also test as a non-admin user (a database on
                                           # this machine, not one inside a container)
        [--secret sonarr-key ...]          # values that must never reach the browser

Run it on a test instance: the last check locks the sign-in out for a while
(the lockout is in memory, so a restart clears it). Exit code 0 when every
check passes. Standard library only.
"""

from __future__ import annotations

import argparse
import http.client
import json
import sqlite3
import statistics
import sys
import time
from urllib.parse import quote, urlparse

FAILS: list[str] = []
PASSES = 0


def ok(msg: str) -> None:
    global PASSES
    PASSES += 1
    print(f"  ok   {msg}")


def bad(msg: str) -> None:
    FAILS.append(msg)
    print(f"  FAIL {msg}")


def check(cond: bool, msg: str, detail: str = "") -> None:
    if cond:
        ok(msg)
    else:
        bad(f"{msg}{': ' + detail if detail else ''}")


class Res:
    def __init__(self, status: int, headers: list[tuple[str, str]], body: bytes):
        self.status = status
        self.headers = headers
        self.body = body

    def header(self, name: str) -> str:
        return next((v for k, v in self.headers if k.lower() == name.lower()), "")

    def all(self, name: str) -> list[str]:
        return [v for k, v in self.headers if k.lower() == name.lower()]

    @property
    def text(self) -> str:
        return self.body.decode("utf-8", "replace")

    def json(self):
        try:
            return json.loads(self.body)
        except ValueError:
            return None


class Client:
    def __init__(self, base: str):
        u = urlparse(base)
        self.host, self.port = u.hostname or "127.0.0.1", u.port or 80
        self.hostport = f"{self.host}:{self.port}"
        self.cookie = ""

    def req(self, method: str, path: str, body: bytes | str | None = None, headers: dict | None = None,
            cookie: str | None = None, raw_path: bool = False) -> Res:
        h = {"Host": self.hostport}
        if isinstance(body, str):
            body = body.encode()
        if body is not None and not any(k.lower() == "content-type" for k in (headers or {})):
            h["Content-Type"] = "application/json"
        c = self.cookie if cookie is None else cookie
        if c:
            h["Cookie"] = c
        h.update(headers or {})
        conn = http.client.HTTPConnection(self.host, self.port, timeout=20)
        try:
            conn.putrequest(method, path, skip_host=True, skip_accept_encoding=True)
            for k, v in h.items():
                conn.putheader(k, v)
            if body is not None:
                conn.putheader("Content-Length", str(len(body)))
            conn.endheaders(body)
            r = conn.getresponse()
            res = Res(r.status, r.getheaders(), r.read())
        finally:
            conn.close()
        for v in res.all("set-cookie"):
            if v.startswith("yavka_session="):
                val = v.split(";", 1)[0]
                self.cookie = "" if val == "yavka_session=" else val
        return res

    def login(self, user: str, password: str) -> Res:
        return self.req("POST", "/api/auth/login", json.dumps({"username": user, "password": password}))


def leaks_internals(text: str) -> bool:
    needles = ["panicked", "src/", "src\\", ".rs:", "sqlx", "SQLITE", "stack backtrace", "/root/", "RUST_BACKTRACE"]
    return any(n in text for n in needles)


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("base")
    ap.add_argument("--user", required=True)
    ap.add_argument("--password", required=True)
    ap.add_argument("--viewer-db", help="Yavka's database, to add a non-admin user for the role checks")
    ap.add_argument("--secret", action="append", default=[], help="a widget key that must never appear in an answer")
    a = ap.parse_args()

    anon = Client(a.base)
    admin = Client(a.base)

    print("Without signing in")
    open_ok = {"/api/health", "/api/setup", "/api/session"}
    for path in ["/api/health", "/api/setup", "/api/session", "/api/auth/me", "/api/dashboard", "/api/status",
                 "/api/events", "/api/docker", "/api/host", "/api/widgets", "/api/config",
                 "/api/config/file?path=config.yml", "/api/config/backups", "/api/config/backups/1", "/api/stream"]:
        r = anon.req("GET", path)
        if path in open_ok:
            check(r.status == 200 and not any(k in r.text for k in ('"services"', '"groups"', '"username":"')),
                  f"GET {path} answers without data", f"{r.status} {r.text[:120]}")
        else:
            check(r.status == 401, f"GET {path} needs a session", f"{r.status} {r.text[:120]}")
    for method, path, body in [("POST", "/api/auth/logout", None), ("POST", "/api/auth/password", '{"current":"x","new":"y"}'),
                               ("POST", "/api/services/checks/self", None), ("POST", "/api/config/check", '{"path":"config.yml","text":""}'),
                               ("PUT", "/api/config/file", '{"path":"config.yml","text":"","hash":""}')]:
        r = anon.req(method, path, body)
        check(r.status in (401, 204) and r.status != 200 and "config.yml" not in r.text,
              f"{method} {path} does nothing without a session", f"{r.status} {r.text[:120]}")
    r = anon.req("POST", "/api/setup", json.dumps({"setup_code": "AAAA-BBBB", "username": "mallory", "password": "a long password 123"}))
    check(r.status in (403, 409, 410), "setup cannot run again once there is an admin", f"{r.status} {r.text[:120]}")
    r = anon.req("GET", "/api/dashboard", cookie="yavka_session=" + "A" * 43)
    check(r.status == 401, "a made-up session cookie is refused", str(r.status))
    r = anon.req("GET", "/api/dashboard", cookie="yavka_session=' OR 1=1 --")
    check(r.status == 401, "a session cookie with SQL in it is refused", str(r.status))

    print("Guessing who has an account")
    # Two tries each; the limiter allows five per address before locking.
    def timed(user: str) -> tuple[Res, float]:
        t = time.perf_counter()
        r = anon.login(user, "certainly wrong password")
        return r, time.perf_counter() - t
    known = [timed(a.user) for _ in range(2)]
    unknown = [timed("nobody-here-xq") for _ in range(2)]
    check(400 <= known[0][0].status < 500 and known[0][0].status == unknown[0][0].status and known[0][0].text == unknown[0][0].text,
          "a wrong password and an unknown user get the same answer", f"{known[0][0].text} / {unknown[0][0].text}")
    tk, tu = statistics.median(t for _, t in known), statistics.median(t for _, t in unknown)
    check(max(tk, tu) / max(min(tk, tu), 1e-4) < 3, "and take about as long (no timing hint)", f"{tk*1000:.0f} ms vs {tu*1000:.0f} ms")

    print("Signing in")
    before = admin.cookie
    r = admin.login(a.user, a.password)
    if r.status != 200:
        bad(f"sign in as {a.user}: {r.status} {r.text[:200]}")
        return report()
    ok(f"signed in as {a.user}")
    cookie = next(v for v in r.all("set-cookie") if v.startswith("yavka_session="))
    flags = cookie.lower()
    check("httponly" in flags, "the session cookie is HttpOnly (scripts cannot read it)", cookie)
    check("samesite=strict" in flags or "samesite=lax" in flags, "the session cookie is SameSite", cookie)
    check("path=/" in flags, "the session cookie covers the whole site", cookie)
    check(admin.cookie != before and len(admin.cookie) > 30, "a fresh, long session token on sign-in")
    r = admin.req("GET", "/api/auth/me")
    check(r.status == 200 and r.json() and r.json().get("is_admin") is True, "the account is an admin", r.text[:100])

    print("Cross-site requests and DNS rebinding")
    for origin in ["https://evil.example.com", "null", f"http://{admin.hostport}.evil.example.com", f"http://evil{admin.hostport}"]:
        r = admin.req("POST", "/api/config/check", json.dumps({"path": "config.yml", "text": "title: x"}), headers={"Origin": origin})
        check(r.status == 403, f"a write with Origin {origin} is refused", f"{r.status} {r.text[:100]}")
    r = admin.req("POST", "/api/config/check", json.dumps({"path": "config.yml", "text": "title: x"}), headers={"Sec-Fetch-Site": "cross-site"})
    check(r.status == 403, "a write marked Sec-Fetch-Site: cross-site is refused", str(r.status))
    r = admin.req("POST", "/api/auth/login", "username=a&password=b", headers={"Content-Type": "application/x-www-form-urlencoded"})
    check(r.status in (400, 403, 415), "a plain HTML form cannot sign in (JSON only)", str(r.status))
    r = admin.req("POST", "/api/config/check", '{"path":"config.yml","text":"title: x"}', headers={"Content-Type": "text/plain"})
    check(r.status in (400, 415), "a text/plain body (no CORS preflight) is refused", str(r.status))
    r = admin.req("OPTIONS", "/api/config/file", headers={"Origin": "https://evil.example.com", "Access-Control-Request-Method": "PUT"})
    check(not r.header("access-control-allow-origin"), "no CORS: other sites cannot read answers", r.header("access-control-allow-origin"))
    for host in ["evil.example.com", "yavka.lan.evil.example.com", "127.0.0.1.nip.io", "localhost.evil.com"]:
        r = admin.req("GET", "/api/dashboard", headers={"Host": host})
        check(r.status in (400, 403, 421) and '"groups"' not in r.text, f"Host: {host} is refused (DNS rebinding)", f"{r.status}")
    r = admin.req("GET", "/api/health", headers={"Host": "yavka.lan"})
    check(r.status == 200, "Host: yavka.lan is allowed", str(r.status))

    print("Reading files it should not")
    for p in ["../../../../etc/passwd", "/etc/passwd", "..\\..\\Windows\\win.ini", "C:\\Windows\\win.ini",
              "../yavka.db", "%2e%2e/%2e%2e/etc/passwd", "lab/../../yavka.db", "config.yml\x00.png", "\\\\server\\share\\x"]:
        r = admin.req("GET", "/api/config/file?path=" + quote(p, safe=""))
        check(r.status in (400, 403, 404) and "root:" not in r.text and "SQLite" not in r.text and "[fonts]" not in r.text,
              f"the config editor will not read {p!r}", f"{r.status} {r.text[:120]}")
        r = admin.req("PUT", "/api/config/file", json.dumps({"path": p, "text": "pwned: true", "hash": ""}))
        check(r.status in (400, 403, 404, 409, 422), f"nor write {p!r}", f"{r.status} {r.text[:120]}")
    for bid in ["../1", "1%20OR%201=1", "-1", "99999999999999999999", "abc"]:
        r = admin.req("GET", f"/api/config/backups/{bid}")
        check(r.status in (400, 404) and not leaks_internals(r.text), f"backup id {bid!r} is refused cleanly", f"{r.status} {r.text[:100]}")
    for p in ["/..%2f..%2fCargo.toml", "/%2e%2e/%2e%2e/Cargo.toml", "/../../../etc/passwd", "/_app/../../Cargo.toml",
              "/..\\..\\Cargo.toml", "/data/yavka.db", "/yavka.db", "/config/config.yml", "/.env"]:
        r = admin.req("GET", p)
        check("[workspace]" not in r.text and "root:" not in r.text and "SQLite format" not in r.text and "title:" not in r.text,
              f"the web server does not serve {p}", f"{r.status} {r.text[:80]}")

    print("Making the server call somewhere (SSRF)")
    for sid in ["http://169.254.169.254/latest/meta-data", "..%2f..%2fapi%2fconfig", "nope--nothing"]:
        r = admin.req("POST", f"/api/services/{sid}")
        check(r.status in (400, 404), f"check-now only takes services from the config, not {sid!r}", f"{r.status} {r.text[:100]}")
    r = admin.req("GET", "/api/widgets?url=http://169.254.169.254/")
    check(r.status == 200 and "169.254" not in r.text, "widgets ignore a URL from the browser", str(r.status))

    print("Bad input")
    for body in ["{", "[]", '{"username": 1, "password": true}', '{"username": "' + "a" * 100_000 + '", "password": "x"}', "\xff\xfe"]:
        r = anon.req("POST", "/api/auth/login", body.encode("utf-8", "surrogateescape") if isinstance(body, str) else body)
        check(400 <= r.status < 500 and not leaks_internals(r.text), f"login with a broken body ({body[:20]!r}) is a clean 4xx", f"{r.status} {r.text[:100]}")
    r = admin.req("PUT", "/api/config/file", json.dumps({"path": "config.yml", "text": "x" * (3 * 1024 * 1024), "hash": ""}))
    check(r.status in (400, 413, 422), "a 3 MB config is refused", f"{r.status} {r.text[:100]}")
    r = admin.req("POST", "/api/config/check", json.dumps({"path": "config.yml", "text": "a: &a [*a, *a]\nb: " + "*a " * 10}))
    check(r.status in (200, 400, 422) and not leaks_internals(r.text), "recursive YAML anchors do not hang or crash it", f"{r.status}")
    bomb = "a: &a [x, x, x, x, x, x, x, x, x]\n" + "".join(f"{chr(98 + i)}: &{chr(98 + i)} [*{chr(97 + i)}, *{chr(97 + i)}, *{chr(97 + i)}, *{chr(97 + i)}, *{chr(97 + i)}, *{chr(97 + i)}, *{chr(97 + i)}, *{chr(97 + i)}, *{chr(97 + i)}]\n" for i in range(8))
    t = time.perf_counter()
    r = admin.req("POST", "/api/config/check", json.dumps({"path": "config.yml", "text": bomb}))
    check(r.status in (200, 400, 422) and time.perf_counter() - t < 5, "a YAML 'billion laughs' is answered quickly", f"{r.status} in {time.perf_counter() - t:.1f} s")
    r = admin.req("DELETE", "/api/config/file?path=config.yml")
    check(r.status == 405, "DELETE on the config is not a thing", str(r.status))
    r = admin.req("TRACE", "/api/dashboard")
    check(r.status in (405, 400, 404) and "Cookie" not in r.text, "TRACE does not echo the request", str(r.status))
    r = admin.req("GET", "/api/nothing-here")
    check(r.status == 404 and "<html" not in r.text.lower(), "an unknown API path is a 404, not the web app", f"{r.status} {r.text[:60]}")

    print("Headers")
    for path in ["/api/dashboard", "/"]:
        r = admin.req("GET", path)
        check(r.header("x-content-type-options") == "nosniff", f"{path}: nosniff")
        check(r.header("x-frame-options") == "DENY" and "frame-ancestors 'none'" in r.header("content-security-policy"),
              f"{path}: cannot be framed (clickjacking)")
        check(r.header("referrer-policy") == "no-referrer", f"{path}: no referrer to other sites")
    html = admin.req("GET", "/").text
    csp = html.lower().split('http-equiv="content-security-policy" content="', 1)[-1].split('"', 1)[0] if "content-security-policy" in html.lower() else ""
    script = next((d for d in csp.split(";") if d.strip().startswith("script-src")), "")
    check(bool(script) and "'unsafe-inline'" not in script and "'unsafe-eval'" not in script,
          "the web app has a CSP that allows no inline or eval'd scripts", script or "no CSP")
    r = admin.req("GET", "/api/dashboard")
    check("no-store" in r.header("cache-control") or "private" in r.header("cache-control"),
          "API answers are not cached by proxies", r.header("cache-control"))

    print("Secrets")
    everything = ""
    for path in ["/api/dashboard", "/api/widgets", "/api/status", "/api/events?limit=100", "/api/config",
                 "/api/config/file?path=config.yml", "/api/config/backups", "/api/host", "/api/docker", "/api/session", "/api/auth/me"]:
        everything += admin.req("GET", path).text
    check("password_hash" not in everything and "$argon2" not in everything, "no password hashes in any answer")
    check(admin.cookie.split("=", 1)[1] not in everything, "the session token is never echoed back")
    for s in a.secret:
        check(s not in everything, f"the widget secret {s[:4]}... never reaches the browser, even an admin's")

    if a.viewer_db:
        print("A signed-in user who is not an admin")
        con = sqlite3.connect(a.viewer_db)
        hash_, = con.execute("SELECT password_hash FROM users WHERE username = ?", (a.user.lower(),)).fetchone()
        con.execute("INSERT OR REPLACE INTO users (username, password_hash, is_admin, created_at, password_changed_at) VALUES ('viewer-test', ?, 0, strftime('%s','now'), strftime('%s','now'))", (hash_,))
        con.commit()
        con.close()
        viewer = Client(a.base)
        r = viewer.login("viewer-test", a.password)
        check(r.status == 200 and r.json().get("is_admin") is False, "signed in as viewer-test", f"{r.status} {r.text[:100]}")
        check(viewer.req("GET", "/api/dashboard").status == 200, "a viewer can see the dashboard")
        for method, path, body in [("GET", "/api/config", None), ("GET", "/api/config/file?path=config.yml", None),
                                   ("PUT", "/api/config/file", '{"path":"config.yml","text":"title: pwned","hash":""}'),
                                   ("POST", "/api/config/check", '{"path":"config.yml","text":""}'),
                                   ("GET", "/api/config/backups", None), ("GET", "/api/config/backups/1", None)]:
            r = viewer.req(method, path, body)
            check(r.status == 403, f"a viewer cannot {method} {path}", f"{r.status} {r.text[:100]}")
        w = viewer.req("GET", "/api/widgets").json() or {}
        errors = [x.get("error") for x in w.get("widgets", []) if x.get("error")]
        check(all("admin can see why" in e for e in errors), "a viewer sees widget failures without the details", str(errors[:2]))
        con = sqlite3.connect(a.viewer_db)
        con.execute("DELETE FROM sessions WHERE user_id = (SELECT id FROM users WHERE username = 'viewer-test')")
        con.execute("DELETE FROM users WHERE username = 'viewer-test'")
        con.commit()
        con.close()

    print("Sessions end")
    old = admin.cookie
    r = admin.req("POST", "/api/auth/logout")
    check(r.status in (200, 204), "sign out", str(r.status))
    r = anon.req("GET", "/api/dashboard", cookie=old)
    check(r.status == 401, "the old session token is dead after signing out (not just the cookie)", str(r.status))

    print("Brute force")
    statuses = [anon.login(a.user, f"guess number {i}").status for i in range(8)]
    check(429 in statuses, "repeated wrong passwords are locked out", str(statuses))
    r = anon.login(a.user, a.password)
    check(r.status == 429 and r.header("retry-after").isdigit(), "even the right password waits out the lockout, with Retry-After",
          f"{r.status} retry-after={r.header('retry-after')}")
    return report()


def report() -> int:
    print()
    if FAILS:
        print(f"{len(FAILS)} of {PASSES + len(FAILS)} checks failed:")
        for f in FAILS:
            print(f"  - {f}")
        return 1
    print(f"All {PASSES} checks passed.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
