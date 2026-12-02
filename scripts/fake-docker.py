"""A stand-in for the Docker API, for trying Docker discovery without Docker.

Answers GET /containers/json with a fixed list (some labelled, some not).
Run: python scripts/fake-docker.py [port]   (default 2399)
Then start Yavka with YAVKA_DOCKER=tcp://127.0.0.1:2399.
Send SIGINT to stop. POST /stop/<name> marks a container exited (for tests).
"""

import json
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer


def port(public, private, kind="tcp"):
    return {"IP": "0.0.0.0", "PrivatePort": private, "PublicPort": public, "Type": kind}


CONTAINERS = [
    {
        "Id": "1a" * 32,
        "Names": ["/jellyfin"],
        "Image": "jellyfin/jellyfin:latest",
        "State": "running",
        "Status": "Up 3 hours (healthy)",
        "Ports": [port(8096, 8096), port(1900, 1900, "udp")],
        "Labels": {"yavka.enable": "true", "yavka.group": "Media", "yavka.description": "Movies and shows"},
    },
    {
        "Id": "2b" * 32,
        "Names": ["/grafana"],
        "Image": "grafana/grafana-oss:11",
        "State": "running",
        "Status": "Up 3 hours",
        "Ports": [port(3001, 3000)],
        "Labels": {"yavka.enable": "true", "yavka.group": "Monitoring", "yavka.tags": "metrics, graphs"},
    },
    {
        "Id": "3c" * 32,
        "Names": ["/restic-backup"],
        "Image": "restic/restic:0.17",
        "State": "exited",
        "Status": "Exited (1) 12 minutes ago",
        "Ports": [],
        "Labels": {"yavka.enable": "true", "yavka.name": "Nightly backup", "yavka.icon": "archive"},
    },
    {
        "Id": "4d" * 32,
        "Names": ["/sonarr"],
        "Image": "lscr.io/linuxserver/sonarr:latest",
        "State": "running",
        "Status": "Up 2 days",
        "Ports": [port(8989, 8989)],
        "Labels": {"com.docker.compose.project": "arr"},
    },
    {
        "Id": "5e" * 32,
        "Names": ["/qbittorrent"],
        "Image": "lscr.io/linuxserver/qbittorrent:latest",
        "State": "running",
        "Status": "Up 2 days",
        "Ports": [port(8080, 8080), port(6881, 6881), port(6881, 6881, "udp")],
        "Labels": {},
    },
    {
        "Id": "6f" * 32,
        "Names": ["/home-assistant"],
        "Image": "ghcr.io/home-assistant/home-assistant:stable",
        "State": "running",
        "Status": "Up 5 days",
        "Ports": [port(8123, 8123)],
        "Labels": None,
    },
    {
        "Id": "7a" * 32,
        "Names": ["/redis"],
        "Image": "redis:7",
        "State": "running",
        "Status": "Up 5 days",
        "Ports": [],
        "Labels": {"yavka.enable": "false"},
    },
]


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path.startswith("/containers/json"):
            body = json.dumps(CONTAINERS).encode()
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
        else:
            self.send_error(404)

    def do_POST(self):
        name = self.path.removeprefix("/stop/")
        for c in CONTAINERS:
            if c["Names"] == ["/" + name]:
                c["State"], c["Status"] = "exited", "Exited (137) 1 second ago"
        self.send_response(204)
        self.end_headers()

    def log_message(self, *args):
        pass


if __name__ == "__main__":
    p = int(sys.argv[1]) if len(sys.argv) > 1 else 2399
    print(f"fake Docker API on 127.0.0.1:{p}", flush=True)
    ThreadingHTTPServer(("127.0.0.1", p), Handler).serve_forever()
