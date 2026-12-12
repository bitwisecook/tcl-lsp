# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
#
# This program is free software: you can redistribute it and/or modify
# it under the terms of the GNU Affero General Public License as published by
# the Free Software Foundation, either version 3 of the License, or
# (at your option) any later version.
#
# This program is distributed in the hope that it will be useful,
# but WITHOUT ANY WARRANTY; without even the implied warranty of
# MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
# GNU Affero General Public License for more details.
#
# You should have received a copy of the GNU Affero General Public License
# along with this program.  If not, see <https://www.gnu.org/licenses/>.
#
# SPDX-License-Identifier: AGPL-3.0-or-later

"""Render the library's Rustdoc pages as linked GitHub Markdown."""

import argparse
import posixpath
import re
import subprocess
from pathlib import Path
from urllib.parse import quote, urlsplit

from lxml import etree, html

ROOT = Path(__file__).resolve().parents[2]
OUTPUT = ROOT / "bindings/bigip/rendered/rust-api"
SOURCE_PREFIX = "src/tcl_bigip_rest/"
ANCHOR_PREFIX = "RUSTDOCANCHOR"


def remove_chrome(main):
    removable = main.xpath('.//button | .//script | .//a[contains(@class, "anchor")]')
    for node in removable:
        node.drop_tree()
    for node in main.xpath(".//details | .//summary"):
        node.tag = "div"
    for node in main.xpath(".//a[@class] | .//span[@class] | .//code[@class]"):
        node.attrib.pop("class", None)


def insert_anchors(main):
    names = {}
    for node in main.xpath(".//*[@id]"):
        if node.tag not in {"div", "section", "details", "h2", "h3", "h4", "dt"}:
            continue
        token = f"{ANCHOR_PREFIX}{len(names)}END"
        names[token] = quote(node.get("id"), safe="-_.:")
        anchor = etree.Element("p")
        anchor.text = token
        node.addprevious(anchor)
    return names


def rewrite_links(main, page, known, aliases):
    for anchor in main.xpath(".//a[@href]"):
        url = urlsplit(anchor.get("href"))
        if url.scheme or not url.path:
            continue
        target = posixpath.normpath(posixpath.join(page.parent.as_posix(), url.path))
        target = aliases.get(target, target)
        if target in known:
            filename = Path(target).with_suffix(".md").as_posix()
            href = posixpath.relpath(filename, page.parent.as_posix())
            anchor.set("href", href + (f"#{url.fragment}" if url.fragment else ""))
        elif target.startswith(SOURCE_PREFIX):
            source = (
                ROOT
                / "rust/tcl-bigip-rest/src"
                / target.removeprefix(SOURCE_PREFIX).removesuffix(".html")
            )
            if source.is_file():
                href = posixpath.relpath(source, OUTPUT / page.parent)
                line = url.fragment.split("-", 1)[0]
                anchor.set("href", href + (f"#L{line}" if line.isdigit() else ""))
            else:
                anchor.drop_tag()
        else:
            anchor.drop_tag()


def render(path, page, known, aliases):
    main = html.parse(str(path)).xpath('//*[@id="main-content"]')[0]
    title = main.xpath("./div/h1")[0]
    heading = " ".join(title.text_content().split()).removesuffix("Copy item path")
    title.getparent().drop_tree()
    remove_chrome(main)
    anchors = insert_anchors(main)
    rewrite_links(main, page, known, aliases)
    result = subprocess.run(
        ["pandoc", "--from=html-native_divs-native_spans", "--to=gfm", "--wrap=none"],
        input=html.tostring(main, encoding="unicode"),
        text=True,
        check=True,
        capture_output=True,
    )
    body = re.sub(
        rf"(?m)^{ANCHOR_PREFIX}\d+END$",
        lambda match: f'<a name="{anchors[match[0]]}"></a>',
        result.stdout,
    )
    manual = posixpath.relpath(OUTPUT.parent / "rust.md", OUTPUT / page.parent)
    cleaned = "\n".join(line.rstrip() for line in body.strip().splitlines())
    provenance = "<!-- Generated with render-rust-reference.py. -->"
    return f"# {heading.rstrip()}\n\n{provenance}\n\n[Rust manual]({manual})\n\n{cleaned}\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("rustdoc", type=Path, help="Cargo target's doc directory")
    parser.add_argument(
        "--check", action="store_true", help="Report differences without overwriting"
    )
    args = parser.parse_args()

    crate = args.rustdoc / "tcl_bigip_rest"
    files = [path for path in crate.rglob("*.html") if path.name != "all.html"]
    if not files:
        parser.error(f"no Rustdoc pages in {crate}")
    known = {}
    aliases = {}
    for path in files:
        page = path.relative_to(args.rustdoc)
        document = html.parse(str(path))
        redirects = document.xpath('//meta[@http-equiv="refresh"]/@content')
        if redirects:
            target = redirects[0].split("URL=", 1)[1]
            aliases[page.as_posix()] = posixpath.normpath(
                posixpath.join(page.parent.as_posix(), target)
            )
        else:
            known[page.as_posix()] = path
    expected = set()
    for name, path in sorted(known.items()):
        page = Path(name)
        destination = OUTPUT / page.with_suffix(".md")
        expected.add(destination)
        content = render(path, page, known, aliases)
        if args.check:
            if not destination.is_file() or destination.read_text() != content:
                parser.error(
                    f"reference needs regeneration: {destination.relative_to(ROOT)}"
                )
        else:
            destination.parent.mkdir(exist_ok=True, parents=True)
            destination.write_text(content)

    obsolete = set(OUTPUT.rglob("*.md")) - expected
    if obsolete:
        parser.error(
            f"obsolete generated pages: {', '.join(str(page.relative_to(ROOT)) for page in sorted(obsolete))}"
        )


if __name__ == "__main__":
    main()
