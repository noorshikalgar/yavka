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

## Design

The research, design spec, build plan and visual concepts are in [docs/design](docs/design).

## Licence

AGPL-3.0-only. Icons are from [Lucide](https://lucide.dev) (ISC). Fonts are Atkinson Hyperlegible Next and Mono (SIL Open Font License).
