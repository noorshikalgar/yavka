# Yavka

A self-hosted homepage for your homelab, with the calm of a spy's operations console.

*Yavka* (явка) is old spy slang for a safe house: the place where you check in.

> Status: early development. Nothing to install yet.

## What it will do

- Show every service in your lab with live status, response time and 24-hour history. The checks run on the server, not in your browser.
- Find Docker containers from their labels and suggest tiles for them.
- Show the host's CPU, memory, disk, temperature and network.
- Read live numbers from Proxmox, Pi-hole/AdGuard, Portainer, Jellyfin, Sonarr/Radarr, Uptime Kuma, Home Assistant and TrueNAS.
- Keep the config in one YAML file you can put in git, and also let you edit it in the browser.
- Be secure by default:
  - admin login;
  - no open proxy;
  - API keys never reach the browser.
- Ship as one small Docker image.

## Development

You need Rust 1.85+, Node 22 and pnpm.

```sh
# server, API only, on :8470
cargo run -p yavka-server

# web app with hot reload on :5470 (talks to the server above)
cd web && pnpm install && pnpm dev

# everything together, like production
cd web && pnpm build && cd ..
YAVKA_WEB_DIR=web/build cargo run -p yavka-server
```

Tests:

```sh
cargo test && cargo clippy --all-targets -- -D warnings
cd web && pnpm check && pnpm test
scripts/smoke.sh http://127.0.0.1:8470   # against a running server
```

Docker:

```sh
docker build -f deploy/Dockerfile -t yavka .
docker compose -f deploy/docker-compose.yml up -d
```

Settings come from environment variables:

| Variable | Default | Meaning |
|---|---|---|
| `YAVKA_BIND` | `0.0.0.0:8470` | Address and port to listen on |
| `YAVKA_DATA_DIR` | `./data` (`/data` in Docker) | Config file and database |
| `YAVKA_WEB_DIR` | unset (`/web` in Docker) | Built web app; when unset, only the API is served |
| `RUST_LOG` | `yavka=info,tower_http=warn` | Log detail |

## Design

The research, design spec, build plan and visual concepts are in [docs/design](docs/design).

## Licence

AGPL-3.0-only. Icons are from [Lucide](https://lucide.dev) (ISC). Fonts are Atkinson Hyperlegible Next and Mono (SIL Open Font License).
