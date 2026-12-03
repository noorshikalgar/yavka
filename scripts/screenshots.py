"""Screenshots for the README and the landing page, from the demo lab.

    python scripts/fake-apps.py 2400 &
    bash scripts/demo/run.sh
    python scripts/screenshots.py            # writes docs/screenshots/*.png

Needs Playwright for Python; it drives the Microsoft Edge or Chrome already
on the machine (BROWSER=chrome to pick), so no browser is downloaded.
"""

from __future__ import annotations

import json
import os
import sys
import time
import urllib.request
from pathlib import Path

from playwright.sync_api import sync_playwright

BASE = os.environ.get("BASE", "http://127.0.0.1:8473")
OUT = Path(__file__).resolve().parent.parent / "docs" / "screenshots"
USER, PASS = "asha", "pine street lab 2026"
CODE = "DEMO-CODE-1234"


def post(path: str, body: dict) -> None:
    req = urllib.request.Request(BASE + path, json.dumps(body).encode(), {"content-type": "application/json"})
    try:
        urllib.request.urlopen(req, timeout=10)
    except urllib.error.HTTPError as e:
        if e.code not in (403, 409, 410):  # already set up is fine
            raise


def main() -> int:
    OUT.mkdir(parents=True, exist_ok=True)
    post("/api/setup", {"setup_code": CODE, "username": USER, "password": PASS})
    channel = "chrome" if os.environ.get("BROWSER") == "chrome" else "msedge"
    with sync_playwright() as p:
        browser = p.chromium.launch(channel=channel)

        def page(width: int, height: int, scale: float, theme: str, mobile: bool = False):
            ctx = browser.new_context(viewport={"width": width, "height": height}, device_scale_factor=scale,
                                      is_mobile=mobile, has_touch=mobile, color_scheme="dark", reduced_motion="reduce")
            ctx.add_init_script(f"localStorage.setItem('yavka.theme', '{theme}')")
            pg = ctx.new_page()
            r = pg.request.post(BASE + "/api/auth/login", data={"username": USER, "password": PASS})
            assert r.ok, r.text()
            return pg

        def dashboard(pg) -> None:
            pg.goto(BASE + "/")
            pg.wait_for_selector(".wid", timeout=20000)
            # Let the widgets fill and the sparklines draw, then move the mouse away.
            pg.wait_for_function("document.querySelectorAll('.wid').length >= 8", timeout=20000)
            time.sleep(2.5)
            pg.mouse.move(0, 0)

        pg = page(1440, 900, 1.5, "readable")
        dashboard(pg)
        pg.screenshot(path=OUT / "dashboard.png")
        print("dashboard.png")

        pg = page(1440, 900, 1.5, "black-metal")
        dashboard(pg)
        pg.screenshot(path=OUT / "black-metal.png")
        print("black-metal.png")

        pg = page(390, 844, 2, "readable", mobile=True)
        dashboard(pg)
        pg.screenshot(path=OUT / "phone.png")
        print("phone.png")

        # The editor, reviewing a new service before it is saved.
        pg = page(1440, 900, 1.5, "readable")
        pg.goto(BASE + "/config?add=1&name=Immich&url=http%3A%2F%2Fphotos.lan%3A2283&group=Apps&icon=image")
        pg.wait_for_selector("dialog[open]", timeout=10000)
        pg.locator("dialog[open]").get_by_role("button", name="Add to the file").click()
        time.sleep(0.8)
        pg.keyboard.press("Control+s")
        time.sleep(1.2)
        pg.mouse.move(0, 0)
        pg.screenshot(path=OUT / "editor.png")
        print("editor.png")
        browser.close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
