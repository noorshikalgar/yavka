"""Art for the README's top: the YAVKA wordmark, and the screenshots framed
as macOS browser windows.

    python scripts/screenshots.py      # first, for fresh screenshots
    python scripts/readme-art.py       # writes docs/brand/ and docs/screenshots/mac-*.webp

Needs Playwright for Python and Pillow; it drives the Microsoft Edge or
Chrome already on the machine (BROWSER=chrome to pick).
"""

from __future__ import annotations

import base64
import io
import os
import sys
from pathlib import Path

from PIL import Image
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parent.parent
SHOTS = ROOT / "docs" / "screenshots"
BRAND = ROOT / "docs" / "brand"
FONT = ROOT / "site" / "fonts" / "russo-one-latin-400-normal.woff2"

# The window's address bar shows this.
ADDRESS = "yavka.lan"
FRAMES = {"dashboard": "dashboard.png", "editor": "editor.png", "black-metal": "black-metal.png"}


def data_url(path: Path, mime: str) -> str:
    return f"data:{mime};base64," + base64.b64encode(path.read_bytes()).decode()


def wordmark_html(color: str) -> str:
    return f"""<!doctype html><html><head><style>
@font-face {{ font-family: 'Russo One'; src: url({data_url(FONT, 'font/woff2')}) format('woff2'); }}
html, body {{ margin: 0; background: transparent; }}
#wm {{ display: inline-block; padding: 6px 4px 6px 10px; font: 400 64px/1 'Russo One'; letter-spacing: .1em;
       color: {color}; text-transform: uppercase; }}
</style></head><body><span id="wm">Yavka</span></body></html>"""


# A dark Safari-like window: traffic lights, back and forward, a centred
# address field, and the screenshot below. Sizes are CSS pixels; the page is
# rendered at 2x so the screenshot keeps its full resolution.
ICON = 'fill="none" stroke="#8e8e93" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"'


def frame_html(shot: Path) -> str:
    w, h = Image.open(shot).size
    cw, ch = w // 2, h // 2
    return f"""<!doctype html><html><head><style>
html, body {{ margin: 0; background: transparent; }}
#stage {{ display: inline-block; padding: 36px 56px 72px; }}
.win {{ width: {cw}px; border-radius: 12px; overflow: hidden; background: #1e1e1e;
        box-shadow: 0 0 0 1px rgba(0,0,0,.55), inset 0 0 0 1px rgba(255,255,255,.10),
                    0 28px 70px rgba(0,0,0,.42), 0 10px 24px rgba(0,0,0,.28); }}
.bar {{ height: 52px; display: grid; grid-template-columns: 1fr auto 1fr; align-items: center; padding: 0 16px;
        background: linear-gradient(#323234, #2a2a2c); border-bottom: 1px solid #0d0d0d;
        box-shadow: inset 0 1px 0 rgba(255,255,255,.08); font-family: -apple-system, 'Segoe UI', system-ui, sans-serif; }}
.left, .right {{ display: flex; align-items: center; gap: 18px; }}
.right {{ justify-content: flex-end; }}
.lights {{ display: flex; gap: 8px; margin-right: 6px; }}
.lights i {{ width: 12px; height: 12px; border-radius: 50%; display: block; }}
.lights i:nth-child(1) {{ background: #ff5f57; box-shadow: inset 0 0 0 .5px #e0443e; }}
.lights i:nth-child(2) {{ background: #febc2e; box-shadow: inset 0 0 0 .5px #dea123; }}
.lights i:nth-child(3) {{ background: #28c840; box-shadow: inset 0 0 0 .5px #1aab29; }}
.addr {{ width: {int(cw * 0.42)}px; height: 30px; border-radius: 8px; background: #1c1c1e;
         box-shadow: inset 0 0 0 1px rgba(255,255,255,.06); display: flex; align-items: center; justify-content: center;
         gap: 6px; color: #e5e5e7; font-size: 13px; letter-spacing: .01em; }}
.shot {{ display: block; width: {cw}px; height: {ch}px; }}
</style></head><body><div id="stage"><div class="win">
<div class="bar">
  <div class="left">
    <div class="lights"><i></i><i></i><i></i></div>
    <svg width="18" height="18" viewBox="0 0 24 24" {ICON}><rect x="3" y="4" width="18" height="16" rx="2.5"/><path d="M9 4v16"/></svg>
    <svg width="14" height="18" viewBox="0 0 14 24" {ICON}><path d="M10 6l-6 6 6 6"/></svg>
    <svg width="14" height="18" viewBox="0 0 14 24" fill="none" stroke="#5a5a5e" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M4 6l6 6-6 6"/></svg>
  </div>
  <div class="addr">
    <svg width="11" height="13" viewBox="0 0 22 26" fill="#a1a1a6"><path d="M5 11V8a6 6 0 0 1 12 0v3h1.5A1.5 1.5 0 0 1 20 12.5v10a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 2 22.5v-10A1.5 1.5 0 0 1 3.5 11zm2.5 0h7V8a3.5 3.5 0 0 0-7 0z"/></svg>
    {ADDRESS}
  </div>
  <div class="right">
    <svg width="18" height="18" viewBox="0 0 24 24" {ICON}><path d="M12 3v12M8 7l4-4 4 4"/><path d="M6 11H5a1 1 0 0 0-1 1v8a1 1 0 0 0 1 1h14a1 1 0 0 0 1-1v-8a1 1 0 0 0-1-1h-1"/></svg>
    <svg width="18" height="18" viewBox="0 0 24 24" {ICON}><path d="M12 5v14M5 12h14"/></svg>
    <svg width="18" height="18" viewBox="0 0 24 24" {ICON}><rect x="3" y="7" width="14" height="14" rx="2"/><path d="M7 3h12a2 2 0 0 1 2 2v12"/></svg>
  </div>
</div>
<img class="shot" src="{data_url(shot, 'image/png')}" alt="">
</div></div></body></html>"""


def main() -> int:
    BRAND.mkdir(parents=True, exist_ok=True)
    channel = "chrome" if os.environ.get("BROWSER") == "chrome" else "msedge"
    with sync_playwright() as p:
        browser = p.chromium.launch(channel=channel)
        page = browser.new_page(device_scale_factor=2, viewport={"width": 1400, "height": 900})

        # The wordmark, for GitHub's dark and light themes.
        for name, color in (("wordmark-dark.png", "#dbdbdb"), ("wordmark-light.png", "#1c1c1c")):
            page.set_content(wordmark_html(color))
            page.evaluate("document.fonts.ready")
            page.locator("#wm").screenshot(path=str(BRAND / name), omit_background=True)
            print("wrote", BRAND / name)

        # The screenshots in a macOS window.
        for name, src in FRAMES.items():
            shot = SHOTS / src
            if not shot.exists():
                print(f"missing {shot}; run scripts/screenshots.py first", file=sys.stderr)
                return 1
            page.set_viewport_size({"width": Image.open(shot).size[0] // 2 + 140, "height": 900})
            page.set_content(frame_html(shot))
            png = page.locator("#stage").screenshot(omit_background=True)
            out = SHOTS / f"mac-{name}.webp"
            Image.open(io.BytesIO(png)).save(out, "WEBP", quality=90, method=6)
            print("wrote", out, f"{out.stat().st_size // 1024} KB")
        browser.close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
