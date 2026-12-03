<div align="center">

<img src="docs/brand/mark.svg" width="88" height="88" alt="Yavka logo">

<h1>
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/brand/wordmark-dark.png">
  <img src="docs/brand/wordmark-light.png" alt="Yavka" height="44">
</picture>
</h1>

**Your homelab, at a glance.**

A self-hosted homepage for the services you run at home: live health checks, numbers from your apps, the host's vitals, and a config you keep in git. One 19 MB image.

[![Release](https://img.shields.io/github/v/tag/noorshikalgar/yavka?label=release&color=d7a85d)](CHANGELOG.md)
[![CI](https://github.com/noorshikalgar/yavka/actions/workflows/ci.yml/badge.svg)](https://github.com/noorshikalgar/yavka/actions/workflows/ci.yml)
[![License: AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-d7a85d)](LICENSE)
[![Image](https://img.shields.io/badge/image-ghcr.io-2496ed?logo=docker&logoColor=white)](https://github.com/noorshikalgar/yavka/pkgs/container/yavka)
![Platforms](https://img.shields.io/badge/platforms-amd64%20%7C%20arm64-555)
![Rust](https://img.shields.io/badge/server-Rust-b7410e)
![SvelteKit](https://img.shields.io/badge/web-SvelteKit-ff3e00)

[Website](https://noorshikalgar.github.io/yavka/) · [Docs](https://noorshikalgar.github.io/yavka/docs/) · [Features](#features) · [Install](#install) · [Configure](#your-lab-configyml) · [Backups](#backups) · [Security](#security) · [Changelog](CHANGELOG.md)

<br>

<img src="docs/screenshots/mac-dashboard.webp" alt="The Yavka dashboard in a browser window: a headline saying one service, Nextcloud, needs a look, four summary numbers, a radar of every checked service, and tiles with live numbers from Jellyfin, Sonarr and Radarr." width="900">

</div>

## Features

*Yavka* is old Russian spy slang for a safe house: the place where you check in. It has the calm of a spy's operations console.

- **Live health checks.** HTTP, TCP or container checks run on the server, with 24 hours of history on every tile. A service is down after two misses in a row, so one glitch does not flap it.
- **Numbers from your apps.** Proxmox, TrueNAS, Pi-hole, AdGuard Home, Portainer, Jellyfin, Sonarr, Radarr, Uptime Kuma and Home Assistant. The server reads them; API keys never reach the browser.
- **The host's vitals.** CPU, memory, disks, temperature and network, every 5 s.
- **Tiles from Docker labels.** Start a container with `yavka.enable=true` and its tile appears.
- **One YAML file you can keep in git.** Split it into files if you like, or edit it in the browser with a diff, a check before saving and a backup of every version.
- **Secure by default.** Sign-in required, a setup code for the first account, no open proxy, brute-force lockout, and a tiny image with no shell.
- **Readable.** Large type, every colour checked for contrast, problems first, keyboard shortcuts, and a layout that works on a phone. Two themes.
- **Small.** One Docker image of about 19 MB, for amd64 and arm64.

| | |
|---|---|
| ![The config editor reviewing a change before saving](docs/screenshots/mac-editor.webp) | ![The dashboard in the Black Metal theme](docs/screenshots/mac-black-metal.webp) |
| The config editor: review the diff, then save. | The Black Metal theme. |

## Install

The [docs](https://noorshikalgar.github.io/yavka/docs/) walk through every step, for Compose, Portainer and `docker run`.

With Docker:

```sh
docker run -d --name yavka --restart unless-stopped \
  -p 8470:8470 \
  -v yavka-config:/config -v yavka-data:/data \
  ghcr.io/noorshikalgar/yavka:latest
```

With Compose, use [deploy/docker-compose.yml](deploy/docker-compose.yml): every option is in it, commented. In Portainer, go to Stacks, Add stack, Web editor, and paste [deploy/portainer-stack.yml](deploy/portainer-stack.yml); its options are variables you fill in below the editor.

The image runs as a non-root user with a read-only root filesystem and no capabilities. It has the server binary, the web app and CA certificates, and nothing else.

## First run

1. Open `http://<your-server>:8470`.
2. Yavka asks for a **setup code**, which it prints in its log:
   ```sh
   docker logs yavka
   # ... Yavka is not set up yet. Open it in a browser and enter this setup code: 7KQM-4XPD
   ```
   This stops whoever reaches the page first from taking over your lab. To choose the code yourself, set `YAVKA_SETUP_CODE`.
3. Choose the admin's username and password. You are signed in.
4. Add your services in `config.yml` (below), or with **Add a service** in the browser's config editor. The dashboard updates as you save.

## Your lab: config.yml

Everything on the dashboard comes from one file, `config.yml` (or `config.yaml`), in Yavka's config folder:

| Running | Config folder |
|---|---|
| Docker | `/config` inside the container (a volume, or a folder of yours mounted there) |
| Natively | `~/.config/yavka` (`$XDG_CONFIG_HOME/yavka`; `%APPDATA%\yavka` on Windows) |

**The easiest way to edit it is in the browser:** sign in as the admin, open the account menu and choose **Edit the config** (see [Editing the config in the browser](#editing-the-config-in-the-browser)). That works however you installed Yavka, Portainer included, with no access to the server's files. To edit the file in your own editor or keep it in git, mount a folder of yours as `/config` instead of the volume; Yavka runs as user 10001, so either make the folder writable for it or set `user:` to your own ids (see [deploy/docker-compose.yml](deploy/docker-compose.yml)).

The [docs](https://noorshikalgar.github.io/yavka/docs/config.html) explain the YAML rules and every setting, with examples.

On first start Yavka writes a starter `config.yml` with commented examples, and `config.schema.json` next to it. With VS Code's YAML extension, that gives you completion and checks as you type. Yavka reloads a moment after you save; if something is wrong, the dashboard says which file and line, and keeps showing the last version that worked.

```yaml
title: My lab

groups:
  - name: Infrastructure
    icon: server            # a Lucide icon name; left out, Yavka picks one
    services:
      - name: Proxmox VE
        url: https://pve.lan:8006
        description: Hypervisor
      - name: Pi-hole
        url: http://dns.lan/admin
        tags: [dns, adblock]

bookmarks:
  - name: Router
    url: http://192.168.1.1
```

### Split it into files

As the lab grows, keep each part in its own file and include them. Paths and globs are relative to the file that includes them, and must stay inside the config folder. Groups with the same name in several files are merged.

```yaml
# config.yml
title: My lab
include:
  - lab/infrastructure.yaml
  - lab/media/*.yaml
```

```yaml
# lab/media/jellyfin.yaml
groups:
  - name: Media
    services:
      - name: Jellyfin
        url: http://media.lan:8096
```

### Health checks

Every service is checked from the server, every 30 s, with an HTTP GET of its `url`. A service counts as:
- **down** after 2 failed checks in a row, so one glitch does not flap the tile;
- **slow** when it answers in over 3 times its usual time (the 24-hour median) and over 500 ms.

The dashboard shows each service's last 24 hours and its uptime, and updates live as checks come in.

```yaml
services:
  - name: Notes
    url: http://notes.lan
    check: false                       # don't check this one
  - name: Nextcloud
    url: https://cloud.lan
    check: https://cloud.lan/status.php  # check another address
  - name: Database
    url: http://db.lan
    check:
      type: tcp                        # just see if the port is open
      url: db.lan:5432
  - name: Immich
    url: https://photos.lan
    check:
      type: container                  # ask Docker: running and healthy? (needs YAVKA_DOCKER)
      container: immich_server
  - name: Paperless
    url: http://docs.lan
    check:
      expect: [200-299]                # which HTTP codes mean "up"
      keyword: Paperless               # text the answer must contain
      interval: 1m                     # 10s to 1h
      timeout: 10s                     # 1s to 30s
      verify_tls: true                 # check the certificate too
```

By default HTTP codes 200-399, 401 and 403 count as up, since an answer at all means the service is running. TLS certificates are not verified unless you ask, because homelabs often use self-signed ones and a check sends no secrets.

### Widgets: numbers from your apps

A service can show a few numbers from the app's own API on its tile: the download queue, blocked queries, running VMs. Yavka's server reads them; the browser only gets the numbers, never the keys.

A widget goes under a service, indented like its other settings:

```yaml
# config.yml
groups:
  - name: Media
    services:
      - name: Radarr
        url: http://192.168.1.20:7878
        widget:
          type: radarr
          key: ${RADARR_KEY}      # read from Yavka's environment variable RADARR_KEY
```

A key takes two sides: `${NAME}` in `config.yml` says which variable to read, and the variable itself is set **on Yavka's container**. You choose the names (letters, digits and `_`). `${NAME}` works in `key`, `password` and `username`, and must be the whole value.

```yaml
# docker-compose.yml
services:
  yavka:
    environment:
      RADARR_KEY: 8b1e4d7a2c9f0e3b6a5d8c1f4e7b0a2d
      ADGUARD_PASSWORD: your-adguard-password
```

**In Portainer it takes two steps.** A variable added below the stack editor only fills in `${...}` inside the stack file; it reaches Yavka only when the stack file also lists it under `environment:` (as `RADARR_KEY: ${RADARR_KEY:-}`). [deploy/portainer-stack.yml](deploy/portainer-stack.yml) has a line ready for each widget: remove its `#`, then update the stack.

With Docker secrets, set `NAME_FILE` to the secret's path instead (`RADARR_KEY_FILE: /run/secrets/radarr_key`); the file is read each time, so a new key needs no restart. A key written straight into `config.yml` works too, but Yavka warns about it: anyone who can read the file can read the key.

The [widget docs](https://noorshikalgar.github.io/yavka/docs/widgets.html) have a full example for every app, and where to find each key.

Every widget takes `url` (when the API is somewhere other than the service's `url`), `verify_tls: true` (to check the certificate; off by default) and `interval` (how often to read it, 10s to 1h, default 30s). When an app cannot be read, the tile keeps its last numbers, greyed out, and says why. Admins see the reason in full; everyone else sees only that it failed.

| `type` | Shows | Needs |
|---|---|---|
| `sonarr`, `radarr` | queue, missing, health warnings | `key`: Settings, General, API Key |
| `jellyfin` | playing now, movies, series, episodes | `key`: Dashboard, API Keys |
| `pihole` | queries, blocked, share blocked, clients (or "Blocking off") | `password`: the web password or an app password. Pi-hole 5: the API token. None if Pi-hole has no password |
| `adguard` | queries, blocked, share blocked, answer time (or "Protection off") | `username` (written in the file, or `${NAME}`) and `password`, if AdGuard Home has a login |
| `portainer` | running and stopped containers, unhealthy ones, stacks, over all environments | `key`: My account, Access tokens |
| `uptimekuma` | monitors up, down, pending or in maintenance on a status page, its 24-hour uptime | `slug`: the status page's (no key: the page is public) |
| `homeassistant` | up to 4 entities you list in `entities:` (or the version) | `key`: a long-lived access token (your profile, Security) |
| `proxmox` | nodes online, VMs and LXC running, CPU and memory | `key`: an API token, `user@pam!tokenid=secret`, with the PVEAuditor role |
| `truenas` | healthy pools, open alerts, uptime, version | `key`: API Keys, in the top-right menu |

### The host panel

The panel shows the machine Yavka runs on: CPU, memory, disks, temperature and network, updated every 5 s, with 15 minutes of network history.

In Docker it needs nothing for CPU, memory, load, uptime and temperature. Two optional extras:
- **The host's network:** by default the container sees only its own traffic. Mount the host's `/proc` read-only and tell Yavka:
  ```yaml
  volumes:
    - /proc:/host/proc:ro
  environment:
    YAVKA_HOST_PROC: /host/proc
  ```
- **More disks:** by default it shows the disk of Yavka's data folder. Mount others read-only and list them:
  ```yaml
  # docker-compose.yml
  volumes:
    - /mnt/tank:/host/disks/tank:ro
  ```
  ```yaml
  # config.yml
  host:
    name: pve-alpha               # shown on the panel
    disks:
      - {name: Tank, path: /host/disks/tank}
    network: eno1                 # default: the busiest real interface
    # show: false                 # hide the panel
  ```

Bars turn amber at 80% CPU, 85% memory or disk, and 80 °C.

### Tiles from Docker labels

Yavka can read your Docker containers and make tiles from their labels, so a new service shows up when you start it. It is off until you set `YAVKA_DOCKER`.

Yavka only ever reads the container list (`GET /containers/json`); it never starts, stops or changes anything. Give it access in one of two ways:

- **A socket proxy (safer).** The proxy passes on the container list and refuses everything else:
  ```yaml
  services:
    docker-proxy:
      image: lscr.io/linuxserver/socket-proxy:latest
      environment: {CONTAINERS: 1, POST: 0}
      volumes: [/var/run/docker.sock:/var/run/docker.sock:ro]
      read_only: true
      tmpfs: [/run]
    yavka:
      environment:
        YAVKA_DOCKER: tcp://docker-proxy:2375
  ```
- **The socket itself.** Mount it read-only and give Yavka's user the socket's group (`stat -c %g /var/run/docker.sock` prints it):
  ```yaml
  services:
    yavka:
      volumes: [/var/run/docker.sock:/var/run/docker.sock:ro]
      group_add: ["988"]
      environment:
        YAVKA_DOCKER: unix:///var/run/docker.sock
  ```
  The `:ro` does not limit what the Docker API allows, so whoever controls a process with the socket controls Docker. Yavka sends only that one GET request, but the proxy is the safer choice.

Then label the containers you want on the dashboard:

```yaml
services:
  jellyfin:
    image: jellyfin/jellyfin
    ports: ["8096:8096"]
    labels:
      yavka.enable: "true"            # make a tile ("false": never suggest it)
      yavka.group: Media              # default: docker.group, or "Containers"
      yavka.name: Jellyfin            # default: the container name
      yavka.icon: film                # default: guessed from the name
      yavka.description: Movies and shows
      yavka.tags: media, video
      # yavka.url: https://jellyfin.lan   # default: the published port (see below)
      # yavka.port: "8096"            # which published port, when there are several
      # yavka.check: false            # or true, container, an address, tcp://host:port
```

Without `yavka.url`, the tile links to the container's published port on the host name you opened Yavka with (`http://192.168.1.20:8096`), and its check asks Docker whether the container is running and healthy. With a `url`, it gets an HTTP check like any other service.

A labelled container joins the group of that name from `config.yml`, or a new group after them. If `config.yml` already has a service with the same name in that group, the config wins and the dashboard says so.

Containers without labels that publish a port are **suggested**: admins see a Docker panel with "N without a tile", and a list with the labels (or the `config.yml` block) to copy for each. "Add to config" opens the config editor with the service filled in. Containers already in `config.yml` (by name or by published port) and Yavka itself are not suggested.

Optional settings in `config.yml`:

```yaml
docker:
  group: Apps          # the group for containers whose labels name none
  host: nas.lan        # links use this host name instead of the browser's
  suggest: false       # no suggestions
```

When Docker cannot be reached, the tiles stay and their checks say why; the config panel shows the reason too.

### Editing the config in the browser

Admins can edit `config.yml` and the files it includes from the account menu, "Edit the config". The editor:

- checks the text as you type, with each problem's line marked; a problem on the dashboard links to its line here;
- shows what changes before saving (`Ctrl` + `S`), and refuses a change that breaks the config;
- keeps the text a save replaced: the last 30 backups per file, which you can load back into the editor;
- refuses to save over a version that changed since you opened it (in another tab, or on disk);
- adds a service through a short form, written into the file for you to review.

Only the config's own files can be opened, and every save is in the audit log. If the config folder is mounted read-only, the editor says so and keeps to reading.

### Forgot the password?

On the server, run:

```sh
docker exec yavka /yavka reset-password            # the only account
docker exec yavka /yavka reset-password asha       # a named account
```

It prints a new random password and signs that account out everywhere.

### Reaching Yavka by a domain name

Yavka answers to IP addresses, `localhost`, single-word names (`homelab`) and local-only domains (`.lan`, `.local`, `.home.arpa`, `.internal`) out of the box. For any other name, such as `yavka.example.com` behind a reverse proxy, add it to `YAVKA_ALLOWED_HOSTS`. Requests for other names are refused, which protects your lab from DNS rebinding attacks.

## Backups

Everything Yavka keeps is in two places: the config folder (`/config`) and the database (`/data/yavka.db`: accounts, check history, activity, config editor backups). One command copies both, safely, while Yavka runs:

```sh
docker exec yavka /yavka backup
# Backed up to /data/backups/yavka-20261203-071500
```

The backup is a folder with `yavka.db` and `config/`. It lands in the data volume, so copy it somewhere else as well, or point it at a mounted folder: `docker exec yavka /yavka backup /backups`.

```sh
docker cp yavka:/data/backups/yavka-20261203-071500 ./
```

To restore, stop Yavka and run the restore from a one-off container that shares its volumes:

```sh
docker stop yavka
docker run --rm --volumes-from yavka -v "$PWD:/backup:ro" --entrypoint /yavka \
  ghcr.io/noorshikalgar/yavka:latest restore /backup/yavka-20261203-071500
docker start yavka
```

The restore checks the backup first and refuses one that is damaged or not Yavka's. It saves what was there before as `/data/backups/before-restore-…`, so a restore can be undone the same way. The config folder becomes exactly the backup's.

`scripts/drill.sh` rehearses all of this on a real container: it backs up a running Yavka, deletes the container and both volumes, restores into new ones, and checks that the password, config and history all came back.

## Security

Yavka knows where everything in your lab lives, so it is careful by default:

- **Sign-in is required** for everything except the health check and the sign-in pages themselves. The first account needs the setup code from the log.
- **Passwords** are hashed with Argon2id. After 5 wrong passwords the account and the address are locked out, and each further miss doubles the wait (up to 15 minutes). A wrong password and an unknown user get the same answer in the same time.
- **Sessions** are random tokens in an HttpOnly, SameSite cookie; only a hash is stored. Signing out ends the session on the server.
- **Cross-site requests and DNS rebinding are refused:** writes must come from Yavka's own page, and Yavka only answers to the host names it expects (see [Reaching Yavka by a domain name](#reaching-yavka-by-a-domain-name)).
- **No open proxy.** The server only contacts the addresses in your config, never one the browser names.
- **Keys stay on the server.** Widget keys come from environment variables or Docker secrets. The browser gets the numbers, and non-admins do not even get error details.
- **Strict headers:** a Content-Security-Policy with no inline scripts, no framing, no referrer, no sniffing.
- **Docker access is read-only** in what Yavka does: it lists containers and nothing else, ideally through a socket proxy.

`scripts/attack.py` tests all of this from the outside, the way an attacker would: over 100 checks covering access without a session, path traversal in the config editor and the file server, cross-site writes, DNS rebinding, SSRF, broken and oversized input, YAML bombs, user enumeration, session handling, a non-admin trying admin actions, leaked secrets and brute force.

Found a security problem? Please open a private security advisory on GitHub rather than a public issue.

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
scripts/smoke.sh http://127.0.0.1:8470   # end to end, against a fresh server
python scripts/attack.py http://127.0.0.1:8470 --user asha --password '...' --viewer-db data/yavka.db
bash scripts/drill.sh                      # backup and restore, on the Docker image
```

A demo lab for trying the widgets without the real apps: `python scripts/fake-apps.py` answers like Sonarr, Jellyfin, Pi-hole, Proxmox and the rest on port 2400, and `bash scripts/demo/run.sh` starts the Docker image with a made-up lab that reads from it, on port 8473.

Docker:

```sh
docker build -f deploy/Dockerfile -t yavka .
docker run --rm -p 8470:8470 yavka
# both architectures; the server is cross-compiled, nothing is emulated
docker buildx build -f deploy/Dockerfile --platform linux/amd64,linux/arm64 -t yavka .
```

The landing page is plain HTML in [site/](site); a push to `main` that changes it publishes it to GitHub Pages ([.github/workflows/pages.yml](.github/workflows/pages.yml)). Screenshots come from the demo lab: `python scripts/screenshots.py`.

A tag like `v0.2.0` pushed to GitHub publishes the image for both architectures to the GitHub container registry ([.github/workflows/release.yml](.github/workflows/release.yml)).

Settings come from environment variables:

| Variable | Default | Meaning |
|---|---|---|
| `YAVKA_BIND` | `0.0.0.0:8470` | Address and port to listen on |
| `YAVKA_CONFIG_DIR` | `/config` in Docker, else `~/.config/yavka` | The folder with `config.yml` |
| `YAVKA_DATA_DIR` | `/data` in Docker, else `~/.local/share/yavka` | The database |
| `YAVKA_WEB_DIR` | unset (`/web` in Docker) | Built web app; when unset, only the API is served |
| `YAVKA_ALLOWED_HOSTS` | unset | Extra host names, comma-separated; `*.example.com` allowed |
| `YAVKA_SETUP_CODE` | made up and logged | First-run setup code, at least 8 letters or digits |
| `YAVKA_COOKIE_SECURE` | `auto` | `auto` marks the session cookie Secure when a proxy says HTTPS; `true` or `false` to force |
| `YAVKA_HOST_PROC` | `/proc` | Where to read the host's /proc (e.g. `/host/proc` when mounted) |
| `YAVKA_HOST_SYS` | `/sys` | Where to read the host's /sys (temperatures) |
| `YAVKA_DOCKER` | unset (off) | Docker API for tiles from labels: `unix:///var/run/docker.sock` or `tcp://docker-proxy:2375` |
| `YAVKA_LOG` | `info` | Log detail: `error`, `warn`, `info`, `debug` or `trace` (`RUST_LOG`, if set, wins) |
| `YAVKA_LOG_FORMAT` | `text` | `text`, or `json` for one JSON object per line |

The log starts with the version, commit and build date, then the settings and what was found in the database and config. Each line carries a tag (`server`, `config`, `checks`, `widgets`, `docker`, `audit`, `auth`, `http`, `db`); the [docs](https://noorshikalgar.github.io/yavka/docs/running.html#logs) explain them.

To try Docker discovery without Docker, `python scripts/fake-docker.py` answers like the Docker API on port 2399 (start Yavka with `YAVKA_DOCKER=tcp://127.0.0.1:2399`).

Tests against the sandbox (`scripts/smoke.sh` needs a fresh server started with `YAVKA_SETUP_CODE=SMOKE-TEST-CODE`; `scripts/reset-test.sh` wipes it).

## Design

The research, design spec, build plan and visual concepts are in [docs/design](docs/design).

## Licence

AGPL-3.0-only. Icons are from [Lucide](https://lucide.dev) (ISC). Fonts are Atkinson Hyperlegible Next and Mono, and Russo One for the wordmark (all SIL Open Font License).
