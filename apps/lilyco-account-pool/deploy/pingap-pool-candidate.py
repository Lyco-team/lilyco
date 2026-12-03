#!/usr/bin/env python3
"""Generate an offline pingap candidate for the private account pool.

This script never connects to a host and never restarts anything. Feed it a
copied /etc/pingap.toml and write the candidate to a local path. The candidate
uses a separate /pool-app static entry and /pool/* API paths, so it never
overrides the classic /var/www/studio index or the existing /api route family.
"""
from __future__ import annotations

import re
import sys
import tomllib
from pathlib import Path

POOL_BLOCKS = (
    "[upstreams.pool_backend]",
    "[locations.pool_health]",
    "[locations.pool_api]",
    "[plugins.pool_app_dir]",
    "[plugins.pool_app_assets_dir]",
    "[plugins.pool_app_assets_headers]",
    "[locations.pool_app_root]",
    "[locations.pool_app_index]",
    "[locations.pool_app_route]",
    "[locations.pool_app_route_generic]",
    "[locations.pool_app_assets]",
)


def remove_blocks(text: str) -> str:
    for block in POOL_BLOCKS:
        while block in text:
            start = text.find(block)
            end = text.find("\n[", start + 1)
            if end == -1:
                end = len(text)
            text = text[:start] + text[end + 1:]
    return text


def insert_before(text: str, marker: str, block: str) -> str:
    idx = text.find(marker)
    if idx == -1:
        raise SystemExit(f"marker missing: {marker}")
    return text[:idx] + block + text[idx:]




def activate_https_locations(text: str, names: list[str]) -> str:
    marker = "[servers.https]"
    section = text.find(marker)
    if section == -1:
        raise SystemExit("marker missing: [servers.https]")
    list_start = text.find("locations = [", section)
    if list_start == -1 or list_start > text.find("\n[", section + 1):
        raise SystemExit("[servers.https].locations missing")
    open_bracket = text.find("[", list_start)
    close_bracket = text.find("]", open_bracket + 1)
    if close_bracket == -1:
        raise SystemExit("[servers.https].locations unterminated")
    body = text[open_bracket + 1:close_bracket]
    entries = [line.strip().rstrip(",").strip('"') for line in body.splitlines() if line.strip()]
    for name in reversed(names):
        if name not in entries:
            entries.insert(0, name)
    rendered = "locations = [\n" + "".join(f'    "{item}",\n' for item in entries) + "]"
    return text[:list_start] + rendered + text[close_bracket + 1:]


POOL_LOCATION_ORDER = [
    "pool_health",
    "pool_api",
    "pool_app_assets",
    "pool_app_index",
    "pool_app_route",
    "pool_app_root",
    "pool_app_route_generic",
]


def main() -> None:
    if len(sys.argv) != 3:
        raise SystemExit("usage: pingap-pool-candidate.py <current.toml> <candidate.toml>")
    source = Path(sys.argv[1])
    target = Path(sys.argv[2])
    text = remove_blocks(source.read_text(encoding="utf-8"))

    pool_routes = '''[upstreams.pool_backend]
addrs = ["127.0.0.1:8793"]

[locations.pool_health]
enable_reverse_proxy_headers = true
host = "lain42.top"
path = "=/pool/health"
rewrite = "^/pool/health /health"
upstream = "pool_backend"
weight = 10000

[locations.pool_api]
enable_reverse_proxy_headers = true
host = "lain42.top"
path = "/pool/api/"
rewrite = "^/pool/api/(.*) /api/v1/$1"
upstream = "pool_backend"
weight = 9999

'''
    text = insert_before(text, "[locations.a7a_ai_api]", pool_routes)

    static_plugins = '''[plugins.pool_app_dir]
category = "directory"
charset = "utf-8"
index = "index.html"
path = "/var/www/lain42-pool-app"

[plugins.pool_app_assets_dir]
category = "directory"
charset = "utf-8"
max_age = "1h"
path = "/var/www/lain42-pool-app/assets"

[plugins.pool_app_assets_headers]
category = "response_headers"
set_headers = [
    "Cache-Control: public, max-age=3600",
    "X-Content-Type-Options: nosniff",
]

'''
    text = insert_before(text, "[plugins.studio_dir]", static_plugins)

    static_routes = '''[locations.pool_app_assets]
host = "lain42.top"
path = "/pool-app/assets/"
plugins = ["pool_app_assets_dir"]
rewrite = "^/pool-app/assets/(.*)$ /$1"
upstream = "placeholder"
weight = 10001

[locations.pool_app_index]
host = "lain42.top"
path = "=/pool-app/index.html"
plugins = ["pool_app_dir"]
rewrite = "^/pool-app/index.html$ /index.html"
upstream = "placeholder"
weight = 10001

[locations.pool_app_route]
host = "lain42.top"
path = "/pool-app/"
plugins = ["pool_app_dir"]
rewrite = "^/pool-app/(account-pool|my-agent|api-keys|admin|tool|tools|models|shop|downloads|vpn|account)/?$ /index.html"
upstream = "placeholder"
weight = 10001

[locations.pool_app_route_generic]
host = "lain42.top"
path = "/pool-app/"
plugins = ["pool_app_dir"]
rewrite = "^/pool-app/(.*)$ /$1"
upstream = "placeholder"
weight = 10000

[locations.pool_app_root]
host = "lain42.top"
path = "=/pool-app"
plugins = ["pool_app_dir"]
rewrite = "^/pool-app$ /index.html"
upstream = "placeholder"
weight = 10000

'''
    text = insert_before(text, "[locations.force_https]", static_routes)
    text = text.replace(
        "rewrite = \"^/(sub/admin|sub|shop(?:/admin)?|account|status|docs|proxy-guide|gpt-guide|gemini-student|vpn|spine-render|models|product-images|downloads/rembg|downloads/rembg-ui|go|raid)/?$ /$1/index.html\"",
        "rewrite = \"^/(sub/admin|sub|shop(?:/admin)?|account|status|docs|proxy-guide|gpt-guide|gemini-student|vpn|spine-render|models|product-images|downloads/rembg|downloads/rembg-ui|go|raid|pool-app)/?$ /$1/index.html\"",
        1,
    )
    text = activate_https_locations(text, POOL_LOCATION_ORDER)

    target.write_text(text, encoding="utf-8")
    with target.open("rb") as f:
        data = tomllib.load(f)

    expected = {
        "pool_health": ("=/pool/health", 10000, None),
        "pool_api": ("/pool/api/", 9999, None),
        "pool_app_assets": ("/pool-app/assets/", 10001, "^/pool-app/assets/(.*)$ /$1"),
        "pool_app_index": ("=/pool-app/index.html", 10001, "^/pool-app/index.html$ /index.html"),
        "pool_app_route": (
            "/pool-app/",
            10001,
            "^/pool-app/(account-pool|my-agent|api-keys|admin|tool|tools|models|shop|downloads|vpn|account)/?$ /index.html",
        ),
        "pool_app_route_generic": ("/pool-app/", 10000, "^/pool-app/(.*)$ /$1"),
        "pool_app_root": ("=/pool-app", 10000, "^/pool-app$ /index.html"),
    }
    for name, (path, weight, rewrite) in expected.items():
        got = data["locations"][name]
        assert got["path"] == path, (name, got["path"])
        assert got.get("weight") == weight, (name, got.get("weight"))
        if rewrite is not None:
            assert got.get("rewrite") == rewrite, (name, got.get("rewrite"))
    assert data["upstreams"]["pool_backend"]["addrs"] == ["127.0.0.1:8793"]
    assert data["plugins"]["pool_app_dir"]["path"] == "/var/www/lain42-pool-app"
    assert data["plugins"]["pool_app_assets_dir"]["path"] == "/var/www/lain42-pool-app/assets"

    print(f"candidate_written {target}")
    print(
        "tomllib_OK upstreams",
        len(data["upstreams"]),
        "locations",
        len(data["locations"]),
        "plugins",
        len(data.get("plugins", {})),
    )
    for name in expected:
        assert name in data["servers"]["https"]["locations"], f"{name} not active in https server"
        loc = data["locations"][name]
        print(name, loc["path"], "weight", loc.get("weight"))


if __name__ == "__main__":
    main()
