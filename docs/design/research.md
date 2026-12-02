# Homelab dashboard research

2 December 2026. Step 1 of the new homelab dashboard project.

## How this was done

I read comparison write-ups from 2024 to 2026, the projects' own docs, the awesome-selfhosted list, GitHub discussions, and the security advisories. My search tools cannot open Reddit, so I could not quote r/homelab or r/selfhosted threads directly. The project issue trackers and the write-ups that sum up community opinion stand in for them. The RAM and image sizes below differ between sources, so treat them as rough numbers.

## The current tools at a glance

| Tool | Stack | How you configure it | Live data | Built-in auth | Idle RAM (rough) |
|---|---|---|---|---|---|
| Homepage | Next.js | YAML files and Docker labels | 100+ service widgets, called through a server proxy | None (host-header check only) | 40-150 MB |
| Homarr | Next.js, tRPC, Redis | Drag and drop in the browser, stored in a database | About 30 integrations; can start and stop containers | Password, OIDC, LDAP | 120-600 MB |
| Dashy | Vue, Node | YAML plus an in-browser editor | Status checks and widgets, many run in the browser | Historically in the browser; server-side options now | 80-200 MB |
| Glance | Go, single binary | YAML | Feeds, server stats, Docker status, a monitor widget | Added in v0.8 | 20-30 MB |
| Heimdall | PHP | Browser UI, SQLite | A few "enhanced" app tiles | Basic | 60-100 MB |
| Homer | Static files | YAML | Connectivity checks only | None | 5-30 MB |
| Flame | Node, SQLite | Browser UI | Docker discovery, weather; no health checks | Password | 15-80 MB |
| Organizr | PHP | Database | Tabs with embedded apps, Plex/Emby | Multi-user, forward auth | ~100 MB |

Smaller and newer projects with some of the same ideas: Compass (Docker, Kubernetes and Tailscale discovery), Nimbus (visual editor), CoreControl (machine metrics), Muximux (Ctrl+K command palette), Lastboard, UHLD.

## Features, ranked by how often they come up

1. **Live status for every service.** Up or down, response time, at a glance. This is why people move off link-only pages like Homer and Heimdall.
2. **Docker discovery.** Homepage's container labels build most of a layout without hand-writing it. Homarr, Flame and Compass do this too.
3. **Widgets for the common lab apps.** Proxmox, Pi-hole/AdGuard, Jellyfin/Plex, the *arr apps, Uptime Kuma, Portainer, Home Assistant, TrueNAS. Homepage's 100+ integrations are the main reason people stay with it. Glance has almost none, and Homarr dropped some in v1.
4. **Machine stats.** CPU, RAM, disk, temperature, network, ideally for more than one host. Glance users have asked for stats from remote servers.
5. **Fast search and keyboard use.** `/` to search, Ctrl+K palette, number keys. Dashy, Muximux and others have it; people mention it as a reason to pick a tool.
6. **Config that works in git and in the browser.** This is the biggest split in the field: Homepage and Glance are YAML-only, while Homarr and Heimdall keep config in a database.
7. **Small and fast.** Glance (about 20 MB) gets praise. Homarr's 300-600 MB gets complaints.
8. **Real auth.** Built in and checked on the server.
9. **Small extras.** Bookmarks, clock, weather, search engines.
10. **A good phone layout and themes.**
11. **Status history.** Uptime and latency over the last day or week. Few dashboards keep it; people run Uptime Kuma next to their dashboard for this.
12. **Multiple users with their own views.** Homarr and Organizr have it. It matters less in single-admin labs.

## Common complaints

- **Silent YAML failures.** In Homepage, a wrong indent makes a widget stop rendering with no clear error. This is a recurring topic in its Discussions.
- **Confusing host settings.** Homepage's `HOMEPAGE_ALLOWED_HOSTS` must list every hostname with its port, or the page errors out.
- **Breaking upgrades.** Homarr 1.0 needed a fresh install. Homepage 1.0 dropped armv7.
- **Database config.** It cannot be kept in git (Homarr, Heimdall, Organizr). One review says Homarr's editor sometimes loses changes.
- **Heavy images and slow first load.** Homarr and Dashy.
- **Too many options.** Dashy.
- **Stalled projects.** Heimdall and Flame have slowed. One analysis says Homepage's original author has been inactive since September 2024. Homepage also auto-closes feature requests that don't get enough upvotes.
- **No memory of status.** Most status checks run in the browser when the page loads, so there is no history. One homelab project found its "24h" sparkline was empty for new visitors because history only built up in each browser.

## Security: what has gone wrong before

A dashboard can reach every service in the lab and holds their API keys, so mistakes here are costly.

- **DNS rebinding in Homepage (GHSL-2024-096, CVE-2024-42364).** The default install has no auth and did not check the Host header, so any web page the admin visited could read widget data. An earlier API key leak was fixed. The maintainers did not accept the rebinding report as a bug.
- **Client-side auth in Dashy.** Login was checked in the browser and could be bypassed. Dashy's own docs now say client auth is "not a security boundary".
- **Dashy CVE-2026-46485 (CVSS 8.2, fixed in 4.0.8).** The config save endpoint had no server-side check. Anyone could rewrite the config, including the OIDC settings.
- **Dashy CVE-2026-55592 (fixed in 4.3.7).** A `javascript:` URL in a query parameter went straight into an iframe.
- **Dashy's CORS proxy** can fetch any URL when auth is off. Its docs say to turn it off with `DISABLE_PROXY_ENDPOINTS=true`.

Rules to take from this:
- Auth on by default, checked on the server for every endpoint.
- Check Host and Origin headers.
- No generic proxy: only fixed integration calls to targets named in the config.
- API keys never reach the browser.
- Only allow `http` and `https` in URLs.
- Sanitise any feed content.
- Only an admin can write config, and every write is validated.

## The gaps: where a new dashboard can win

1. **Config-as-code and a good editor together.** No popular tool does both. The idea: a YAML file is the source of truth, and the browser editor writes back to it, with validation, a diff before saving, and clear errors that name the line.
2. **Status with memory.** Checks run on the server, with 24-hour and 7-day history, latency sparklines and "down since" times. You get most of what people run Uptime Kuma for, without a second app, while still being able to pull from Uptime Kuma if you have it.
3. **Secure by default.** Built-in admin login, no open proxy, safe against DNS rebinding, keys kept on the server. None of the big four does all of this out of the box.
4. **Small and well integrated.** Glance is small but has few integrations. Homepage has integrations but runs on Next.js. A Rust single binary in a 15-25 MB image with typed integrations would beat both.
5. **A first run that does the work for you.** Scan Docker, suggest tiles, and lint the config, instead of handing you an empty page and a docs site.
6. **A look of its own.** Most dashboards are rounded cards on a gradient. A distinctive but readable theme with a wall-screen (TV) mode would stand out.

## What to build first

**v1 core**
- Service tiles with server-side health checks (HTTP and TCP) and a history sparkline.
- Docker discovery from labels, through a read-only socket or a socket proxy.
- Host stats.
- Search with keyboard shortcuts.
- YAML config with validation and a browser editor that writes back to the file.
- Admin login on by default.
- Phone layout, and respect for reduced motion.

**v1 integrations (6 to 8, behind one typed integration layer)**
Proxmox, Pi-hole or AdGuard, Uptime Kuma, Jellyfin, one *arr app (Sonarr or Radarr), Portainer, Home Assistant, TrueNAS.

**Later**
Agents for more hosts, alerts on status change (ntfy or webhook), multiple users, feeds, wall-screen mode.

## Sources

- Comparisons: [codeshrew lab notes, Feb 2026](https://codeshrew.github.io/ai-lab-notes/posts/2026-02-08_homepage-dashboards-self-hosters-comparison), [Atlas: stay or migrate, Jun 2026](https://laoujin.github.io/Atlas/research/2026-06-06-stay-or-migrate-homelab-dashboard-decision-2026/), [selfhosting.sh best dashboards 2026](https://selfhosting.sh/best/dashboards/), [It's FOSS: 9 homelab dashboards](https://itsfoss.com/homelab-dashboard/), [cloudzy](https://cloudzy.com/blog/best-self-hosted-dashboards/), [homelabstarter](https://homelabstarter.com/homelab-dashboard-homarr-dashy/)
- Lists: [awesome-selfhosted: personal dashboards](https://awesome-selfhosted.net/tags/personal-dashboards.html)
- Projects: [Homepage docs: Docker labels](https://gethomepage.dev/configs/docker/), [Homepage installation and allowed hosts](https://gethomepage.dev/installation/), [Homepage feature requests](https://github.com/gethomepage/homepage/discussions/categories/feature-requests), [Homarr](https://homarr.dev/), [Homarr 1.0 rewrite](https://homarr.dev/blog/2024/09/23/version-1.0/), [Glance configuration](https://raw.githubusercontent.com/glanceapp/glance/HEAD/docs/configuration.md), [Glance remote server stats discussion](https://github.com/glanceapp/glance/discussions/398), [Dashy README](https://raw.githubusercontent.com/lissy93/dashy/master/README.md), [Muximux keyboard shortcuts](https://github.com/mescon/Muximux/wiki/keyboard-shortcuts), [CoreControl](https://www.virtualizationhowto.com/2025/06/corecontrol-is-the-new-self-hosted-dashboard-built-for-home-labs/)
- Security: [GHSL-2024-096 Homepage](https://securitylab.github.com/advisories/GHSL-2024-096_homepage), [Dashy security docs](https://dashy.to/docs/security), [Dashy client-side auth write-up](https://daily.dev/posts/false-security-dashy-s-client-side-authentication-kezge8hak), [CVE-2026-46485](https://www.ionix.io/threat-center/cve-2026-46485/), [CVE-2026-55592](https://www.incibe.es/en/incibe-cert/early-warning/vulnerabilities/cve-2026-55592)
- Status history pitfalls: [home-lab PR on server-side sparkline history](https://github.com/manikpruthi/home-lab/pull/1)
