# Yavka: build plan

Yavka (явка) is Russian spy slang for a safe house or a secret meeting point. It is a self-hosted homepage and dashboard for homelabs.

## Repository

- **Location:** `E:\projects\yavka`, its own git repository, local only until a GitHub repo is given.
- **Branching:** `main` stays clean. Work happens on `feat/...`, `fix/...` and `chore/...` branches, merged with `--no-ff`.
- **Commits:** authored by Noormohammed Shikalgar only, with no co-author lines.

## Stack

- **Backend:** Rust, using Axum and Tokio.
  - reqwest with rustls for checks and integrations.
  - SQLite (sqlx) for check history, sessions and the audit log.
- **Frontend:** SvelteKit with TypeScript, built as static files and embedded in the binary, so there is one file to run.
  - No UI kit; design tokens come from `docs/design/spec.md`.
  - Icons come from Lucide.
- **Live updates:** Server-Sent Events from the server to the browser. No polling from the browser.
- **Image:**
  - Static musl binary on a distroless or scratch base.
  - Target 15-25 MB.
  - amd64 and arm64, runs as a non-root user.
  - Data lives in `/data`.

## Configuration

- **Source of truth:** `config.yml` in its own config folder (`/config` in Docker, `~/.config/yavka` natively), apart from the database in `/data`, so it works well in git. It can `include` more files (paths or globs) to stay modular.
  - A JSON Schema ships with it, so editors give autocompletion.
  - Errors name the line and field, and are shown in the UI as well as the log.
- **Secrets:** come from `${ENV_VAR}` or Docker secrets (`*_FILE`). They are never written into the YAML by the UI.
- **Hot reload:** the server picks up file changes without a restart.
- **Browser editor (admin only):**
  - a form for services and bookmarks, plus a raw YAML view;
  - validation and a diff before saving;
  - the previous version is backed up;
  - every save goes to the audit log.
- **Docker labels:** `yavka.name`, `yavka.group`, `yavka.icon`, `yavka.url`, `yavka.check`, and so on.
  - Found containers are suggested, not added silently.

## Checks and data

- **Check types:**
  - HTTP: status code, response time, optional keyword, TLS expiry;
  - TCP port;
  - Docker container state.
  - Ping is planned for later, because it needs an extra capability.
- **History in SQLite:** 7 days of raw checks, then downsampled to 30 days. This powers the sparklines, uptime figures and "down since".
- **Flap protection:** a service is marked down only after N failed checks in a row (default 3).
- **Host stats:** CPU, memory, disk, temperature, network and uptime, read through mounted `/proc`, `/sys` and disk paths (documented in the compose file).

## Security (it can see the whole lab)

- **Login:**
  - First run creates the admin account, hashed with argon2id.
  - Every API route needs a session, checked on the server, except `/healthz` and login.
- **Cookies:** HttpOnly, Secure, SameSite=Strict, with idle and absolute timeouts.
- **Brute force:** login is rate limited with backoff.
- **Request checks:**
  - an allowed-host list blocks DNS-rebinding attacks;
  - an Origin check guards every state-changing request.
- **No generic proxy:**
  - The server only calls URLs that are written in the config.
  - Integration responses are reduced to the fields the UI shows.
  - API keys never leave the server.
- **Content safety:**
  - a strict CSP with no inline scripts;
  - only `http` and `https` links;
  - every config string is escaped on render.
- **Reverse-proxy login (optional):** a trusted-header mode for Authelia or Authentik, off by default.

## Version 1 features

The feature list agreed at the start, minus the "Later" items:
- service tiles with server-side checks and history;
- Docker discovery;
- host stats;
- situation headline and issue chips;
- perimeter scope;
- activity log;
- search and keyboard shortcuts;
- bookmarks;
- YAML config with the browser editor;
- first-run setup;
- phone layout and PWA;
- reduced motion;
- 8 integrations: Proxmox, Pi-hole/AdGuard, Portainer/Docker, Jellyfin, Sonarr/Radarr, Uptime Kuma, Home Assistant, TrueNAS;
- the security list above;
- backup and restore.

## Phases

Each phase ends with unit tests, the end-to-end smoke script against a running instance, a browser check on desktop and phone, and a `--no-ff` merge.

| Phase | Content |
|---|---|
| 0 | Scaffold: Cargo workspace, SvelteKit app with tokens and both themes, embedded static files, `/healthz`, Dockerfile, smoke script skeleton |
| 1 | First-run setup, admin login, sessions, rate limits, host and Origin checks |
| 2 | Config: load, validate, schema, hot reload; tiles and bookmarks rendered from config |
| 3 | Checks engine, SQLite history, SSE; live tiles with status, latency, sparklines; headline, issue chips, scope, activity |
| 4 | Host stats panel |
| 5 | Docker discovery from labels, with suggestions |
| 6 | Search and keyboard, PWA, phone layout; loading, empty, error, stale and partial states |
| 7 | Config editor in the browser: form and YAML, diff, backup, audit log |
| 8 | Integrations, one per branch: Proxmox, Pi-hole/AdGuard, Portainer, Jellyfin, Sonarr/Radarr, Uptime Kuma, Home Assistant, TrueNAS |
| 9 | Polish pass: every item in the issue log of `docs/design/spec.md` |
| 10 | Release: multi-arch image, Portainer stack, README with screenshots, landing page, attacker-style API test, backup and restore drill |
