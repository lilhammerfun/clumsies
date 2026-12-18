#!/usr/bin/env python3
"""Check local inline images in READMEs and assets in the static site's HTML/CSS."""

from html.parser import HTMLParser
from pathlib import Path
import json
import re
import sys
from urllib.parse import unquote, urlsplit


class Assets(HTMLParser):
    def __init__(self):
        super().__init__()
        self.urls = []

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if tag in {"img", "script", "source"} and attrs.get("src"):
            self.urls.append(attrs["src"])
        if tag in {"img", "source"} and attrs.get("srcset"):
            # Each candidate starts with its URL, optionally followed by a
            # width or pixel density. Data URLs can themselves contain commas.
            self.urls.extend(re.findall(r"(?:^|,)\s*(\S+?)(?=\s|,\s|$)", attrs["srcset"]))
        if tag == "link" and attrs.get("href"):
            self.urls.append(attrs["href"])


def references(text, suffix):
    if suffix == ".css":
        return [value.strip(" \t\n\"'") for value in re.findall(r"url\(([^)]+)\)", text)]
    parser = Assets()
    parser.feed(text)
    if suffix == ".md":
        parser.urls.extend(match[0] or match[1] for match in re.findall(r"!\[[^\]]*\]\(\s*(?:<([^>]+)>|([^\s)]+))[^)]*\)", text))
    return parser.urls


def local_asset(source, root, url):
    parsed = urlsplit(url)
    if parsed.scheme or parsed.netloc or not parsed.path:
        return None
    path = unquote(parsed.path)
    return (root / path.lstrip("/") if path.startswith("/") else source.parent / path).resolve()


def check_downloads(root):
    """Keep browser links, both language guides and the release on the same version."""
    config = root / "apps/desktop/src-tauri/tauri.conf.json"
    version = json.loads(config.read_text(encoding="utf-8"))["version"]
    manifest = root / "deploy/downloads" / f"{version}.sha256"
    if not manifest.is_file():
        sys.exit(f"Missing {manifest.relative_to(root)}. Verify the desktop installers for {version} before publishing.")
    entries = manifest.read_text(encoding="utf-8").splitlines()
    names = set()
    for line in entries:
        match = re.fullmatch(r"[a-f0-9]{64}  (Clumsies_[a-zA-Z0-9._-]+)", line)
        if not match or not match[1].startswith(f"Clumsies_{version}_") or match[1] in names:
            sys.exit(f"Invalid or duplicate entry in {manifest.name}: {line}")
        names.add(match[1])
    desktop = {name for name in names if "_server_" not in name}
    if not desktop or names != desktop:
        sys.exit(f"{manifest.name} must contain desktop installers only")

    def check_links(path, expected):
        source = (root / path).read_text(encoding="utf-8")
        links = set(re.findall(r'/downloads/[^"\s)]+', source))
        required = {f"/downloads/{version}/{name}" for name in expected}
        if links != required:
            sys.exit(f"{path}: download links differ from {manifest.name}: {sorted(links ^ required)}")

    check_links("site/index.html", desktop | {"SHA256SUMS"})
    for prefix in ("docs/", "docs/zh/"):
        check_links(prefix + "server.md", set())
        check_links(prefix + "quickstart/index.md", {"SHA256SUMS"})
    print(f"Verified {len(names)} download links for Clumsies {version}")


def main():
    if sys.argv[1:] == ["--self-test"]:
        assert references('![shot](assets/shot.png "Title") <img src="logo.png">', ".md") == ["logo.png", "assets/shot.png"]
        assert references('![shot](<assets/shot 1.png>)', ".md") == ["assets/shot 1.png"]
        assert references('<link href="/assets/site.css" rel="stylesheet">', ".html") == ["/assets/site.css"]
        assert references('a { background: url("../logo.png") }', ".css") == ["../logo.png"]
        assert references('<img srcset="/small.webp 800w, /large.webp 1600w">', ".html") == [
            "/small.webp", "/large.webp"
        ]
        assert references('<img srcset="data:image/png,x, /large.png 2x">', ".html") == [
            "data:image/png,x", "/large.png"
        ]
        assert references('<source srcset="/portrait.webp">', ".html") == ["/portrait.webp"]
        root = Path("/repo/site")
        assert local_asset(root / "index.html", root, "/assets/logo%20one.png?v=1#x") == root / "assets/logo one.png"
        assert local_asset(root / "assets/site.css", root, "../logo.png") == root / "logo.png"
        for remote in ("https://example.com/image.png", "//example.com/image.png", "data:image/png,x", "#icon"):
            assert local_asset(root / "index.html", root, remote) is None
        print("Documentation asset checks: self-test passed")
        return
    root = Path(__file__).resolve().parent.parent
    readmes = [root / path for path in ("README.md", "README.zh-CN.md", "crates/server/README.md")]
    site = root / "site"
    sources = readmes + sorted(site.rglob("*.html")) + sorted(site.rglob("*.css"))
    missing = []
    for source in sources:
        for url in references(source.read_text(encoding="utf-8"), source.suffix):
            asset = local_asset(source, root if source in readmes else site, url)
            if asset is not None and not asset.is_file():
                missing.append(f"{source.relative_to(root)}: missing asset {url}")
    if missing:
        sys.exit("\n".join(missing))
    print(f"Documentation assets exist in all {len(sources)} checked sources")
    check_downloads(root)


if __name__ == "__main__":
    main()
