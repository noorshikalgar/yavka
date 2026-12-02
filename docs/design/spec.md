# Design spec and open issues

2 December 2026. Everything to keep in mind before and during the build. The concepts still carry the working name "Safehouse"; the product is called Yavka.

## Decisions so far

- **Base design:** `readable.html` is the base for layout, type, components and the default theme. It grew out of v1 (minimal). v2 (windowed console) is rejected.
- **Theme:** the default palette was sampled from the terminal still: amber, sand, olive and green on near-black. Black Metal (Bathory) is a second theme. Themes are swappable token sets.
- **Fonts:** Atkinson Hyperlegible Next for UI text, Atkinson Hyperlegible Mono for numbers and hosts.
- **Icons:** Lucide (ISC licence) only. No emoji.

Concept files live in `docs/design/concepts/`:
- `v1.html`: the approved layout.
- `black-metal.html`: v1 with the Bathory colours.
- `readable.html`: the readability pass plus the terminal palette.
- `v0-hud.html` and `v2.html`: rejected, kept for reference.

## Design tokens (lock before building)

- **Spacing:** a 4/8 grid: 4, 8, 12, 16, 24, 32, 48. No other values.
- **Colour balance (60/30/10):** 60% near-black surfaces, 30% greys for text and lines, 10% accent. Amber means "look here" and is used for nothing else.
- **Status colours:** green = online, amber = slow, red = down. Status is never shown by colour alone: always icon + word + colour.
- **Contrast:**
  - Every text colour is at least 5:1 on every surface (WCAG AA is 4.5:1).
  - Graph lines, icons and borders that carry meaning are at least 3:1 (WCAG 1.4.11).
  - The dimmest allowed text is `#8a8a8a`.
- **Type scale:** 12.5, 13, 14, 15, 16.5, 17, 28, 38. No text below 12.5px.
  - All-caps only for section titles: 13px, bold, 0.1em tracking.
  - Numbers use tabular figures.
- **Radius:** 4 (chips, kbd), 6 (controls), 8 (tiles, panels).
- **Motion:**
  - 200ms ease for hovers, 400ms for entrances.
  - Every animation stops under `prefers-reduced-motion`.

## UX rules (from the guidelines the user shared)

1. **Keep "what it is" apart from "what changes it."** Titles, hosts and status are read-only text. Actions (open, retry, logs, mute, edit) are always buttons or links with their own look, never plain text.
2. **Side tasks stay on the page.** Logs, service details, the config editor and the login prompt open in a drawer or modal. A full page is only for settings.
3. **One main action per screen.** On the overview it is "open the service". Issue chips at the top are the second.
4. **No "AI UI" clichés:**
   - no purple gradients;
   - no emoji as icons;
   - no glassmorphism for its own sake;
   - no fake numbers in the shipped product. Sample data exists only in the demo mode.
5. **Design every state, not just the happy path:**
   - loading (skeleton tiles);
   - empty (no services yet, with a "scan Docker" call to action);
   - error (the check itself failed versus the service is down);
   - stale data (backend unreachable: show the age of the data);
   - partial (an integration key is wrong);
   - recovery (retry, then back to normal).
6. **Spell out responsive and accessibility behaviour:**
   - phone layout and full keyboard navigation;
   - visible focus rings;
   - ARIA labels on icon-only buttons;
   - an `aria-live` region only for real status changes.
7. **Ask before building** when a flow or edge case is unclear.

## Polish issues to fix after the base build

1. **Hidden corner tick on hover (v1).** *Fixed in Phase 2: the ticks sit inside the tile with their own z-index and tiles no longer overlap.* The bottom-right orange tick is covered by the next tile because tiles overlap by 1px. Fix: draw the ticks inside the tile above its neighbours (z-index), or stop overlapping borders. Check both corners on all four edges of the grid.
2. **Better hover animations.** Current hovers are basic. Wanted: subtle and meaningful:
   - the tile lifts with a soft shadow;
   - corner ticks draw in;
   - the icon nudges;
   - the open arrow moves out;
   - the sparkline brightens;
   - a progress ring on retry.
   Each under 250ms, none on touch-only devices, all disabled for reduced motion.
3. **Down tile (Sonarr) is hard to read.**
   - Dark red on dark red has low contrast.
   - "LOST" at 10.5px caps is too small.
   - The sparkline is barely visible.
   - Fix: lighter red (`#f0614f`), sentence-case status pill with icon, a note box, and action buttons. Done in `readable.html`; carry it over.
4. **Small text everywhere in v1.** Hosts, captions, KPI labels, counts and the footer used `#56565b` (2.7:1). Fixed in `readable.html`; carry it over.
5. **Stats as dot-separated strings** ("3 nodes · 14 VMs · 9 LXC") are hard to scan. Use label/value pairs with icons.
6. **Every minute detail pass before release:**
   - truncation with tooltips;
   - relative times with the exact time on hover;
   - units in a lighter weight;
   - alignment of numbers;
   - hit areas of at least 32px;
   - no layout shift when data loads.
