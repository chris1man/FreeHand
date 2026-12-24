"""Keep the shipped icon, theme lockups and generated desktop artwork in sync, without image dependencies."""
from __future__ import annotations

import hashlib
import json
from pathlib import Path
import re
import struct
import xml.etree.ElementTree as ET

from freehand import server

ROOT = Path(__file__).resolve().parents[1]
NS = "{http://www.w3.org/2000/svg}"
PALETTE = ("#FFC42E", "#FF8A2A", "#22C3F3", "#3A78FF", "#FF8A2A",
           "#FF4A4A", "#FF4D8D", "#7A4DFF", "#3A78FF")


def svg(name):
    return ET.parse(ROOT / name).getroot()


def colors(root):
    return tuple(g.find(NS + "stop").get("stop-color") for g in root.iter(NS + "radialGradient"))


def test_signature_and_original_spectrum_match_in_both_themes_and_readme():
    paths = []
    for theme in ("light", "dark"):
        logo = svg(f"src/freehand/web/logo-on-{theme}.svg")
        header = svg(f"docs/assets/readme-header-{theme}.svg")
        assert colors(logo) == colors(header) == PALETTE
        logo_paths = list(logo.iter(NS + "path"))
        header_paths = list(header.iter(NS + "path"))
        mark = logo_paths[0].get("d")
        assert all(p.get("d") == mark for p in logo_paths[:10] + header_paths[:10])
        assert len(logo_paths) == 11 and len(header_paths) == 12
        assert logo_paths[10].get("d") == header_paths[10].get("d")
        for wordmark in (logo_paths[10], header_paths[10]):
            assert wordmark.get("stroke") == wordmark.get("fill")
            assert wordmark.get("stroke-width") == "4"
            assert wordmark.get("stroke-linejoin") == "round"
        paths.append((mark, logo_paths[10].get("d"), logo.get("viewBox")))
    assert paths[0] == paths[1]
    # The favicon is the plain F mark the app shows (test_local_style_has_no_splash_and_a_plain_f_icon), not the
    # sign-in artwork above.
    icon = svg("src/freehand/web/favicon.svg")
    assert icon.get("viewBox") == "0 0 512 512"
    (plate,) = icon.findall(NS + "rect")
    assert plate.get("fill") == "#0B0B0C" and plate.get("rx") == "104"
    mark = icon.find(NS + "text")
    assert mark.text == "F" and mark.get("fill") == "#ffffff"


def test_desktop_rasters_are_current_and_have_the_expected_canvas():
    manifest = json.loads((ROOT / "desktop/build/icons.json").read_text())
    outputs = {"desktop/build/icon.png", "desktop/build/icon-mac.png",
               "desktop/build/icon-freehandt.png", "desktop/build/icon-freehandt-mac.png"}
    sources = {"src/freehand/web/favicon.svg", "src/freehand/web/favicon-freehandt.svg"}
    assert set(manifest["sha256"]) == outputs | sources
    assert manifest["size"] == 1024 and manifest["mac_tile"] == 824
    for name, digest in manifest["sha256"].items():
        data = (ROOT / name).read_bytes()
        assert hashlib.sha256(data).hexdigest() == digest, f"Regenerate desktop icons: {name} has changed"
        if name in outputs:
            assert data[:8] == b"\x89PNG\r\n\x1a\n"
            assert data[12:16] == b"IHDR"
            assert struct.unpack(">IIBB", data[16:26]) == (1024, 1024, 8, 6)


def test_desktop_packages_use_the_current_icons():
    config = json.loads((ROOT / "desktop/src-tauri/tauri.conf.json").read_text())
    icons = config["bundle"]["icon"]
    for needed in ("icons/32x32.png", "icons/128x128.png", "icons/128x128@2x.png", "icons/icon.icns",
                   "icons/icon.ico"):
        assert needed in icons and (ROOT / "desktop/src-tauri" / needed).is_file(), needed
    # the installed app and the notice card draw the desktop product's own mark (the Ft monogram)
    mark = svg("src/freehand/web/favicon-freehandt.svg")
    assert mark.find(NS + "text").text == "Ft" and mark.find(NS + "rect").get("fill") == "#0B0B0C"
    source = (ROOT / "desktop/build/icon-freehandt.png").read_bytes()
    generated = (ROOT / "desktop/src-tauri/icons/icon.png").read_bytes()
    assert generated[:8] == b"\x89PNG\r\n\x1a\n" and struct.unpack(">II", generated[16:24]) == (512, 512)
    assert (ROOT / "desktop/ui/icon.png").read_bytes() == source


def test_web_serves_the_same_brand_assets_that_ship_on_disk():
    for name in ("favicon.svg", "logo-on-light.svg", "logo-on-dark.svg"):
        data, content_type = server.STATIC["/" + name]
        assert content_type == "image/svg+xml"
        assert data == (ROOT / "src/freehand/web" / name).read_bytes()


def test_readme_references_both_updated_headers_with_a_shared_cache_version():
    readme = (ROOT / "README.md").read_text(encoding="utf-8")
    urls = re.findall(r'(?:srcset|src)="(docs/assets/readme-header-(?:light|dark)\.svg\?v=[^"]+)"', readme)
    assert len(urls) == 2
    assert {url.split("?")[0] for url in urls} == {
        "docs/assets/readme-header-light.svg", "docs/assets/readme-header-dark.svg",
    }
    assert len({url.split("?v=")[1] for url in urls}) == 1
    assert all((ROOT / url.split("?")[0]).is_file() for url in urls)


def test_readme_shows_the_benchmark_chart_after_the_title():
    readme = (ROOT / "README.md").read_text(encoding="utf-8")
    chart = "docs/assets/readme-header-benchmarks.png"
    assert readme.index("\n# Freehand\n") < readme.index(chart) < readme.index("\n## The idea\n")
    assert (ROOT / chart).is_file()
