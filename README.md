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

## First run

1. Start Yavka (see Docker below) and open `http://<your-server>:8470`.
2. Yavka asks for a **setup code**, which it prints in its log:
   ```sh
   docker logs yavka
   # ... Yavka is not set up yet. Open it in a browser and enter this setup code: 7KQM-4XPD
   ```
   This stops whoever reaches the page first from taking over your lab. To choose the code yourself, set `YAVKA_SETUP_CODE`.
3. Choose the admin's username and password. You are signed in.

## Your lab: config.yml

Everything on the dashboard comes from one file, `config.yml` (or `config.yaml`), in Yavka's config folder:

| Running | Config folder |
|---|---|
| Docker | `/config` inside the container (a volume, or a folder of yours mounted there) |
| Natively | `~/.config/yavka` (`$XDG_CONFIG_HOME/yavka`; `%APPDATA%\yavka` on Windows) |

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

```yaml
- name: Sonarr
  url: http://sonarr.lan:8989
  widget:
    type: sonarr
    key: ${SONARR_KEY}      # read from the environment variable SONARR_KEY
```

Write keys and passwords as `${NAME}`, and set `NAME` where Yavka runs (`environment:` in compose). With Docker secrets, set `NAME_FILE` to the secret's path instead (`SONARR_KEY_FILE: /run/secrets/sonarr_key`); the file is read each time, so a new key needs no restart. A key written straight into the file works too, but Yavka warns about it: anyone who can read the file can read the key.

Every widget takes `url` (when the API is somewhere other than the service's `url`), `verify_tls: true` (to check the certificate; off by default) and `interval` (how often to read it, 10s to 1h, default 30s). When an app cannot be read, the tile keeps its last numbers, greyed out, and says why. Admins see the reason in full; everyone else sees only that it failed.

| `type` | Shows | Needs |
|---|---|---|
| `sonarr`, `radarr` | queue, missing, health warnings | `key`: Settings, General, API Key |
| `jellyfin` | playing now, movies, series, episodes | `key`: Dashboard, API Keys |
| `pihole` | queries, blocked, share blocked, clients (or "Blocking off") | `password`: the web password or an app password. Pi-hole 5: the API token. None if Pi-hole has no password |
| `adguard` | queries, blocked, share blocked, answer time (or "Protection off") | `username` and `password`, if AdGuard Home has them |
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
| `YAVKA_CONFIG_DIR` | `/config` in Docker, else `~/.config/yavka` | The folder with `config.yml` |
| `YAVKA_DATA_DIR` | `/data` in Docker, else `~/.local/share/yavka` | The database |
| `YAVKA_WEB_DIR` | unset (`/web` in Docker) | Built web app; when unset, only the API is served |
| `YAVKA_ALLOWED_HOSTS` | unset | Extra host names, comma-separated; `*.example.com` allowed |
| `YAVKA_SETUP_CODE` | made up and logged | First-run setup code, at least 8 letters or digits |
| `YAVKA_COOKIE_SECURE` | `auto` | `auto` marks the session cookie Secure when a proxy says HTTPS; `true` or `false` to force |
| `YAVKA_HOST_PROC` | `/proc` | Where to read the host's /proc (e.g. `/host/proc` when mounted) |
| `YAVKA_HOST_SYS` | `/sys` | Where to read the host's /sys (temperatures) |
| `YAVKA_DOCKER` | unset (off) | Docker API for tiles from labels: `unix:///var/run/docker.sock` or `tcp://docker-proxy:2375` |
| `RUST_LOG` | `yavka=info,tower_http=warn` | Log detail |

To try Docker discovery without Docker, `python scripts/fake-docker.py` answers like the Docker API on port 2399 (start Yavka with `YAVKA_DOCKER=tcp://127.0.0.1:2399`).

Tests against the sandbox (`scripts/smoke.sh` needs a fresh server started with `YAVKA_SETUP_CODE=SMOKE-TEST-CODE`; `scripts/reset-test.sh` wipes it).

## Design

The research, design spec, build plan and visual concepts are in [docs/design](docs/design).

## Licence

AGPL-3.0-only. Icons are from [Lucide](https://lucide.dev) (ISC). Fonts are Atkinson Hyperlegible Next and Mono (SIL Open Font License).
