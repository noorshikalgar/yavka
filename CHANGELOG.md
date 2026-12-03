# Changelog

## 0.1.2 (2026-12-03)

- A clearer log. It starts with the version, commit and build date, where Yavka runs and as which user, every setting as understood, and a summary of the database and config. Each line has a UTC time, a level and a tag (`server`, `config`, `checks`, `widgets`, `docker`, `audit`, `auth`, `http`, `db`), with details as `name=value`.
- `YAVKA_LOG` sets how much is logged (`error` to `trace`); `YAVKA_LOG_FORMAT=json` writes one JSON object per line for a log collector. `RUST_LOG` still works and wins when set.
- Logged now: sign-ins and failed sign-ins, lockouts after too many wrong passwords, a widget that cannot read its app (once, not every refresh) and when it reads again, requests that fail or take over 2 seconds, and why the server stops. No password, key or chosen setup code is ever logged.
- `yavka --version` and `/api/health` include the commit.

## 0.1.1 (2026-12-03)

- The dashboard's summary row and tiles share one column grid: the summary cards end where the tiles end, and the radar sits right above the server panel, at every width.
- An AdGuard Home `username` can be read from the environment too (`username: ${ADGUARD_USER}`), like `key` and `password`. Before, `${...}` there was sent as written.
- Documentation pages on the website: getting started, the config file, health checks, widgets and keys, tiles from Docker, the host panel, and running Yavka.
- The Portainer stack and the compose file spell out how widget keys reach Yavka, with a line ready for each app. The compose file uses the published image.
- The unused `TZ` setting is gone from the examples: times are shown in the browser's time zone.

## 0.1.0 (2026-12-03)

The first version.

**The dashboard**
- Tiles grouped as in `config.yml`, with search (`/`), arrow-key movement between tiles, and a filter for only the problems.
- A headline that says what needs a look, four summary numbers, and a radar of every checked service.
- Live updates over one Server-Sent Events stream, with a fallback poll. The page says when it is out of date.
- Installable as a web app. Two themes, Readable and Black Metal.

**Health checks**
- HTTP (codes, keyword, TLS), TCP and Docker container checks, run on the server.
- Down after two misses in a row. Slow when well past the service's usual time.
- 24 hours of response times and 7 days of uptime on every tile, and an activity log.

**Numbers from apps**
- Widgets for Sonarr, Radarr, Jellyfin, Pi-hole (v5 and v6), AdGuard Home, Portainer, Uptime Kuma, Home Assistant, Proxmox and TrueNAS.
- Keys from environment variables or Docker secrets; they never reach the browser.

**The host and Docker**
- CPU, memory, disks, temperature and network of the machine Yavka runs on.
- Tiles from Docker labels, read through the socket or a socket proxy, and suggestions for containers without labels.

**The config**
- One YAML file, which can include others, reloaded as it changes, with clear errors that point at the line.
- An editor in the browser: checks as you type, shows the diff before saving, refuses a broken config or a stale version, and keeps 30 backups per file.

**Security**
- A setup code for the first account, Argon2id passwords, brute-force lockout, and HttpOnly SameSite sessions.
- Host and Origin checks against DNS rebinding and cross-site requests. A strict Content-Security-Policy.
- Tested from the outside by `scripts/attack.py` (over 100 checks).

**Running it**
- One image of about 19 MB for amd64 and arm64: a static binary on an empty base, non-root, read-only.
- Compose file and Portainer stack.
- `yavka backup` and `yavka restore`, rehearsed end to end by `scripts/drill.sh`. `yavka reset-password` for a forgotten password.
