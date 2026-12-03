"""Fake homelab apps for trying Yavka's widgets without the real ones.

Run: python scripts/fake-apps.py [port]   (default 2400)

Each app lives under its own path, so one port serves them all:
  http://127.0.0.1:2400/sonarr      key: sonarr-key
  http://127.0.0.1:2400/radarr      key: radarr-key       (an old Radarr: no wanted/missing)
  http://127.0.0.1:2400/jellyfin    key: jellyfin-key
  http://127.0.0.1:2400/pihole      password: pihole-pass (v6 API, sessions)
  http://127.0.0.1:2400/pihole5     password: pihole5-token (v5 API)
  http://127.0.0.1:2400/adguard     username: admin, password: adguard-pass
  http://127.0.0.1:2400/portainer   key: portainer-key
  http://127.0.0.1:2400/kuma        slug: home
  http://127.0.0.1:2400/hass        key: hass-token
  http://127.0.0.1:2400/proxmox     key: root@pam!yavka=proxmox-secret
  http://127.0.0.1:2400/truenas     key: truenas-key
The numbers drift a little on each request, like a real lab.
"""

import base64
import json
import random
import secrets
import sys
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlparse

START = time.time()
PIHOLE_SIDS: dict[str, float] = {}


def drift(n: int, spread: int = 3) -> int:
    return max(0, n + random.randint(-spread, spread))


class Handler(BaseHTTPRequestHandler):
    server_version = "FakeApps/1"

    def log_message(self, fmt, *args):  # quiet
        pass

    # ---------- helpers ----------
    def send(self, code: int, body) -> None:
        data = json.dumps(body).encode()
        self.send_response(code)
        self.send_header("content-type", "application/json")
        self.send_header("content-length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def denied(self) -> None:
        self.send(401, {"error": "Unauthorized"})

    def header(self, name: str) -> str:
        return self.headers.get(name, "")

    def body(self) -> dict:
        n = int(self.headers.get("content-length") or 0)
        try:
            return json.loads(self.rfile.read(n) or b"{}")
        except ValueError:
            return {}

    # ---------- routing ----------
    def do_GET(self) -> None:
        self.route("GET")

    def do_POST(self) -> None:
        self.route("POST")

    def do_DELETE(self) -> None:
        self.route("DELETE")

    def route(self, method: str) -> None:
        u = urlparse(self.path)
        parts = u.path.strip("/").split("/", 1)
        app, rest = parts[0], "/" + (parts[1] if len(parts) > 1 else "")
        q = parse_qs(u.query)
        fn = getattr(self, f"app_{app}", None)
        if fn is None:
            return self.send(404, {"error": f"no app {app}"})
        fn(method, rest, q)

    # ---------- the apps ----------
    def arr(self, rest: str, key: str, missing: bool, queue: int) -> None:
        if self.header("X-Api-Key") != key:
            return self.denied()
        if rest == "/api/v3/queue/status":
            return self.send(200, {"totalCount": drift(queue, 1), "count": queue, "errors": False, "warnings": queue > 3})
        if rest == "/api/v3/wanted/missing" and missing:
            return self.send(200, {"page": 1, "pageSize": 1, "totalRecords": 37, "records": []})
        if rest == "/api/v3/health":
            return self.send(200, [{"source": "IndexerStatusCheck", "type": "warning", "message": "Indexers unavailable: 1"}])
        self.send(404, {"message": "NotFound"})

    def app_sonarr(self, method, rest, q):
        self.arr(rest, "sonarr-key", True, 4)

    def app_radarr(self, method, rest, q):
        self.arr(rest, "radarr-key", False, 1)

    def app_jellyfin(self, method, rest, q):
        auth = self.header("Authorization") + self.header("X-Emby-Token")
        if "jellyfin-key" not in auth:
            return self.denied()
        if rest == "/Sessions":
            playing = {"NowPlayingItem": {"Name": "Stalker"}, "UserName": "asha"}
            return self.send(200, [playing, {"UserName": "ravi"}, playing if random.random() > 0.5 else {}])
        if rest == "/Items/Counts":
            return self.send(200, {"MovieCount": 1204, "SeriesCount": 87, "EpisodeCount": 4310, "SongCount": 0})
        self.send(404, {})

    def app_pihole(self, method, rest, q):
        if rest == "/api/auth" and method == "POST":
            if self.body().get("password") != "pihole-pass":
                return self.send(401, {"session": {"valid": False, "sid": None, "message": "password incorrect"}})
            sid = secrets.token_urlsafe(16)
            PIHOLE_SIDS[sid] = time.time()
            return self.send(200, {"session": {"valid": True, "sid": sid, "validity": 1800}})
        sid = self.header("X-FTL-SID") or (q.get("sid") or [""])[0]
        if sid not in PIHOLE_SIDS:
            return self.send(401, {"error": {"key": "unauthorized", "message": "Unauthorized"}})
        if rest == "/api/stats/summary":
            total = drift(48210, 40)
            blocked = drift(6120, 20)
            return self.send(200, {
                "queries": {"total": total, "blocked": blocked, "percent_blocked": blocked * 100 / total},
                "clients": {"active": 14, "total": 22},
                "gravity": {"domains_being_blocked": 182344},
            })
        if rest == "/api/dns/blocking":
            return self.send(200, {"blocking": "enabled", "timer": None})
        self.send(404, {"error": {"key": "not_found"}})

    def app_pihole5(self, method, rest, q):
        if rest == "/api/auth":
            return self.send(404, {})
        if rest == "/admin/api.php":
            if (q.get("auth") or [""])[0] != "pihole5-token":
                return self.send(200, [])
            return self.send(200, {"dns_queries_today": 30120, "ads_blocked_today": 4012, "ads_percentage_today": 13.32, "status": "enabled"})
        self.send(404, {})

    def app_adguard(self, method, rest, q):
        want = "Basic " + base64.b64encode(b"admin:adguard-pass").decode()
        if self.header("Authorization") != want:
            return self.denied()
        if rest == "/control/stats":
            return self.send(200, {"num_dns_queries": drift(91234, 50), "num_blocked_filtering": 10233, "avg_processing_time": 0.0042})
        if rest == "/control/status":
            return self.send(200, {"protection_enabled": True, "running": True, "version": "v0.107.57"})
        self.send(404, {})

    def app_portainer(self, method, rest, q):
        if self.header("X-API-Key") != "portainer-key":
            return self.denied()
        if rest == "/api/endpoints":
            snap = lambda run, stop, unhealthy, stacks: [{  # noqa: E731
                "RunningContainerCount": run, "StoppedContainerCount": stop,
                "HealthyContainerCount": run - unhealthy, "UnhealthyContainerCount": unhealthy, "StackCount": stacks,
            }]
            return self.send(200, [
                {"Id": 1, "Name": "local", "Status": 1, "Snapshots": snap(18, 2, 1, 6)},
                {"Id": 2, "Name": "pi", "Status": 1, "Snapshots": snap(5, 0, 0, 2)},
            ])
        self.send(404, {})

    def app_kuma(self, method, rest, q):
        if rest == "/api/status-page/heartbeat/home":
            beat = lambda s: [{"status": 1, "msg": ""}, {"status": s, "msg": ""}]  # noqa: E731
            return self.send(200, {
                "heartbeatList": {"1": beat(1), "2": beat(1), "3": beat(0), "4": beat(1), "5": beat(3)},
                "uptimeList": {"1_24": 1, "2_24": 0.998, "3_24": 0.91, "4_24": 1, "5_24": 1},
            })
        if rest.startswith("/api/status-page/heartbeat/"):
            return self.send(404, {"ok": False, "msg": "Status Page Not Found"})
        self.send(404, {})

    def app_hass(self, method, rest, q):
        if self.header("Authorization") != "Bearer hass-token":
            return self.send(401, {"message": "Invalid authentication"})
        if rest == "/api/config":
            return self.send(200, {"version": "2026.11.3", "location_name": "Home"})
        states = {
            "sensor.outside_temperature": ("6.4", {"unit_of_measurement": "°C", "friendly_name": "Outside"}),
            "binary_sensor.front_door": ("off", {"friendly_name": "Front door", "device_class": "door"}),
            "light.living_room": ("on", {"friendly_name": "Living room"}),
            "sensor.broken": ("unavailable", {"friendly_name": "Garage power"}),
        }
        if rest.startswith("/api/states/"):
            ent = rest.rsplit("/", 1)[1]
            if ent not in states:
                return self.send(404, {"message": "Entity not found."})
            st, attrs = states[ent]
            return self.send(200, {"entity_id": ent, "state": st, "attributes": attrs})
        self.send(404, {})

    def app_proxmox(self, method, rest, q):
        if self.header("Authorization") != "PVEAPIToken=root@pam!yavka=proxmox-secret":
            return self.send(401, None)
        if rest == "/api2/json/cluster/resources":
            g = 1024**3
            return self.send(200, {"data": [
                {"type": "node", "node": "pve1", "status": "online", "cpu": 0.12 + random.random() / 20, "maxcpu": 16, "mem": 41 * g, "maxmem": 64 * g},
                {"type": "node", "node": "pve2", "status": "online", "cpu": 0.31, "maxcpu": 8, "mem": 20 * g, "maxmem": 32 * g},
                *[{"type": "qemu", "vmid": 100 + i, "status": "running" if i < 5 else "stopped", "template": 0} for i in range(7)],
                {"type": "qemu", "vmid": 900, "status": "stopped", "template": 1},
                *[{"type": "lxc", "vmid": 200 + i, "status": "running" if i < 9 else "stopped"} for i in range(10)],
                {"type": "storage", "storage": "local", "status": "available"},
            ]})
        self.send(404, None)

    def app_truenas(self, method, rest, q):
        if self.header("Authorization") != "Bearer truenas-key":
            return self.denied()
        if rest == "/api/v2.0/pool":
            return self.send(200, [
                {"name": "tank", "status": "ONLINE", "healthy": True},
                {"name": "backup", "status": "DEGRADED", "healthy": False},
            ])
        if rest == "/api/v2.0/alert/list":
            return self.send(200, [
                {"level": "WARNING", "dismissed": False, "formatted": "Pool backup is DEGRADED"},
                {"level": "INFO", "dismissed": False, "formatted": "Update available"},
                {"level": "CRITICAL", "dismissed": True, "formatted": "Old"},
            ])
        if rest == "/api/v2.0/system/info":
            return self.send(200, {"version": "TrueNAS-SCALE-25.04.1", "uptime_seconds": time.time() - START + 864000})
        self.send(404, {})


def main() -> None:
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 2400
    print(f"fake apps on http://127.0.0.1:{port}/<app>", flush=True)
    ThreadingHTTPServer(("127.0.0.1", port), Handler).serve_forever()


if __name__ == "__main__":
    main()
