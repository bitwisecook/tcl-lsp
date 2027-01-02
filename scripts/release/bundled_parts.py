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
"""The licence texts of the crates, web packages and data that we bundle.

`third_party_notices.py` puts them into `THIRD-PARTY-NOTICES.txt`. The crates'
texts come from their sources each time. Those of the web packages are kept in
`licences/web-packages.json`, so that a build without npm can use them.
"""

from __future__ import annotations

import base64
import hashlib
import io
import json
import re
import subprocess
import tarfile
import tempfile
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path


class Problem(Exception):
    """A bundled part without its notice or terms."""


# The shipped programs, WebAssembly files and the Zed extension, as a manifest
# and the packages to take from it (none: the manifest's own).
SHIPPED_CRATES = {
    "Cargo.toml": ("tcl-cli", "tcl-mcp", "tcl-lsp-server"),
    "editors/zed/Cargo.toml": (),
    "rust/tcl-explorer-wasm/Cargo.toml": (),
    "rust/tcl-lsp-server-wasi/Cargo.toml": (),
    "rust/tcl-lsp-server-wasm/Cargo.toml": (),
    "rust/tcl-spec-studio-wasm/Cargo.toml": (),
    "rust/tcl-vm-wasm/Cargo.toml": (),
}

# The npm packages that esbuild puts into our scripts. Those they depend on
# are added from the lock file.
SHIPPED_WEB = {
    "editors/vscode/package-lock.json": (
        "@vscode/wasm-wasi",
        "@vscode/wasm-wasi-lsp",
        "d3-flame-graph",
        "d3-selection",
        "vscode-languageclient",
    ),
    "rust/tcl-spec-studio/web/package-lock.json": (
        "monaco-editor",
        "vscode-jsonrpc",
        "vscode-languageserver-protocol",
        "vscode-oniguruma",
        "vscode-textmate",
    ),
}
WEB_TEXTS = "licences/web-packages.json"
DIAGRAM_PANEL = "editors/vscode/src/diagramPanelHtml.ts"

# The small build of Mermaid names no packages. It has those of Mermaid, apart
# from these.
SMALL_MERMAID = "@mermaid-js/tiny"
NOT_IN_SMALL_MERMAID = frozenset(
    ("cytoscape", "cytoscape-cose-bilkent", "cytoscape-fcose", "elkjs", "katex")
)

# Web packages that we don't ship because of their licence, and bytes that show
# them in a file.
REFUSED = {"elkjs": b"org.eclipse.elk"}

# Texts for parts whose own package has none, or whose licence we choose.
KEPT = {
    "codicons, in monaco-editor": "licences/codicons.txt",
    "purl": "licences/purl.txt",
    "rsqlite-vfs": "licences/rsqlite-vfs.txt",
    "selectors": "licences/MPL-2.0.txt",
    "the compiler support library of Rust": "licences/compiler-builtins.txt",
    "the C library in tcl-lsp-server-wasi.wasm": "licences/wasi-libc.txt",
    "the root certificates of Chromium": (
        "rust/tcl-sslictcl/data/raw/licenses/chromium-LICENSE"
    ),
    "the Trust Stores Observatory": (
        "rust/tcl-sslictcl/data/raw/licenses/trust-stores-observatory-LICENSE"
    ),
}

APACHE = "Apache-2.0"
APACHE_TEXT = "rust/vendor/unicode-segmentation/LICENSE-APACHE"
STANDARD_LIBRARY = "the standard library of Rust"

LICENCE_FILE = re.compile(
    r"^(licen[cs]es?|copying|copyright|unlicense|notices?|third[-_]?party[-_]?notices?)"
    r"([-._].*)?$",
    re.IGNORECASE,
)
CODE = {".rs", ".py", ".js", ".mjs", ".ts", ".c", ".h"}


def clean(text: bytes) -> str:
    lines = text.decode("utf-8", "replace").replace("\r\n", "\n").split("\n")
    return "\n".join(line.rstrip() for line in lines).strip("\n")


def may_use_apache(licence: str) -> bool:
    """Whether Apache-2.0 alone covers a part with this SPDX expression."""
    if re.search(r"\bAND\b", licence):
        return False
    return APACHE in re.split(r"\s*(?:/|\bOR\b)\s*", licence.strip("()"))


def run(command: list[str], directory: Path) -> str:
    done = subprocess.run(
        command, cwd=directory, capture_output=True, text=True, check=False
    )
    if done.returncode:
        raise Problem(f"{' '.join(command)} failed:\n{done.stderr.strip()}")
    return done.stdout


def crates(root: Path) -> dict[tuple[str, str], dict]:
    """Cargo's description of each crate from elsewhere in what we ship."""
    found = {}
    for manifest, packages in SHIPPED_CRATES.items():
        cargo = ["--locked", "--manifest-path", manifest]
        chosen = [word for name in packages for word in ("-p", name)]
        tree = run(
            ["cargo", "tree", *cargo, *chosen, "--edges=normal", "--target=all"]
            + ["--prefix=none", "--format={p}"],
            root,
        )
        wanted = {tuple(line.split()[:2]) for line in tree.splitlines() if line}
        metadata = json.loads(
            run(["cargo", "metadata", *cargo, "--format-version=1"], root)
        )
        vendor = root / "rust/vendor"
        for package in metadata["packages"]:
            key = (package["name"], "v" + package["version"])
            outside = (
                package["source"]
                or vendor in Path(package["manifest_path"]).resolve().parents
            )
            if outside and key in wanted:
                found[key] = package
    return found


def crate_texts(package: dict) -> list[str]:
    """The licence files of a crate, without a text of Apache-2.0 we share."""
    directory = Path(package["manifest_path"]).parent
    shared = may_use_apache(package["license"] or "")
    texts = []
    for path in sorted(directory.rglob("*")):
        inner = path.relative_to(directory)
        if (
            not path.is_file()
            or not LICENCE_FILE.match(path.name)
            or path.suffix in CODE
            # The texts that the `spdx` crate holds as data.
            or inner.parts[:2] == ("src", "text")
        ):
            continue
        if shared and len(inner.parts) == 1 and "notice" not in path.name.lower():
            continue
        texts.append(clean(path.read_bytes()))
    if package["license_file"]:
        texts.append(clean((directory / package["license_file"]).read_bytes()))
    return texts


def closure(
    lock: dict, wanted: tuple[str, ...], without: frozenset[str] = frozenset()
) -> dict[str, dict]:
    """The lock file's entries of `wanted` and all they depend on."""
    entries = lock["packages"]
    found: dict[str, dict] = {}

    def add(name: str, parent: str) -> None:
        while True:
            place = f"{parent}/node_modules/{name}".lstrip("/")
            if place in entries:
                break
            if not parent:
                raise Problem(f"the npm lock file has no {name}")
            parent = parent.rpartition("/node_modules/")[0] if "/" in parent else ""
        if place in found:
            return
        found[place] = entries[place]
        for needed in entries[place].get("dependencies", {}):
            if needed not in without:
                add(needed, place)

    for name in wanted:
        add(name, "")
    return found


def package_name(place: str) -> str:
    return place.rpartition("node_modules/")[2]


def mermaid_build(root: Path) -> tuple[str, str]:
    """The npm package and version of the Mermaid that the Makefile downloads."""
    makefile = (root / "Makefile").read_text("utf-8")
    values = []
    for name in ("MERMAID_PACKAGE", "MERMAID_VERSION"):
        found = re.search(rf"^{name}\s*:=\s*(\S+)", makefile, re.MULTILINE)
        if not found:
            raise Problem(f"the Makefile has no {name}")
        values.append(found[1])
    return values[0], values[1]


def locked_web(root: Path) -> dict[str, dict]:
    found = {}
    for path, wanted in SHIPPED_WEB.items():
        lock = json.loads((root / path).read_text("utf-8"))
        found |= {
            entry["resolved"]: entry | {"name": package_name(place)}
            for place, entry in closure(lock, wanted).items()
        }
    return found


def download(entry: dict) -> tuple[str, str, list[str]]:
    """The name, licence and licence files of an npm package."""
    with urllib.request.urlopen(entry["resolved"], timeout=60) as answer:
        data = answer.read()
    kind, _, expected = entry["integrity"].partition("-")
    if base64.b64encode(hashlib.new(kind, data).digest()).decode() != expected:
        raise Problem(f"{entry['resolved']} is not the locked file")
    texts = []
    licence = entry.get("license", "")
    with tarfile.open(fileobj=io.BytesIO(data)) as archive:
        for member in sorted(archive, key=lambda member: member.name):
            inner = member.name.partition("/")[2]
            if not member.isfile() or "/" in inner:
                continue
            if not LICENCE_FILE.match(inner) or Path(inner).suffix in CODE:
                continue
            if not may_use_apache(licence) or "notice" in inner.lower():
                text = archive.extractfile(member)
                if text is None:
                    raise Problem(f"{entry['resolved']}: {member.name} is not readable")
                texts.append(clean(text.read()))
    return entry["name"], licence, texts


def collect_web(root: Path) -> dict:
    """Fetch the texts of the web packages from the npm registry."""
    package, version = mermaid_build(root)
    small = package == SMALL_MERMAID
    with tempfile.TemporaryDirectory() as tmp:
        directory = Path(tmp)
        (directory / "package.json").write_text(
            json.dumps({"dependencies": {"mermaid": version, package: version}})
        )
        run(["npm", "install", "--package-lock-only", "--ignore-scripts"], directory)
        lock = json.loads((directory / "package-lock.json").read_text("utf-8"))
    mermaid = {
        entry["resolved"]: entry | {"name": package_name(place)}
        for place, entry in closure(
            lock, (package, "mermaid"), NOT_IN_SMALL_MERMAID if small else frozenset()
        ).items()
    }
    parts: dict[str, dict] = {}
    with ThreadPoolExecutor(8) as pool:
        for name, licence, texts in pool.map(
            download, (locked_web(root) | mermaid).values()
        ):
            part = parts.setdefault(name, {"licence": licence, "texts": []})
            if not texts and not may_use_apache(licence):
                raise Problem(f"the npm package {name} ({licence}) has no licence text")
            part["texts"] += [text for text in texts if text not in part["texts"]]
    return {
        "mermaid": f"{package}@{version}",
        "mermaid packages": sorted({entry["name"] for entry in mermaid.values()}),
        "packages": dict(sorted(parts.items())),
    }


def write_web(root: Path) -> None:
    text = json.dumps(collect_web(root), indent=1, ensure_ascii=False)
    (root / WEB_TEXTS).write_text(text + "\n", "utf-8")


def web(root: Path) -> dict[str, dict]:
    """The kept texts of the web packages, if they are those we bundle now."""
    kept = json.loads((root / WEB_TEXTS).read_text("utf-8"))
    bundled = {entry["name"] for entry in locked_web(root).values()}
    bundled.update(kept["mermaid packages"])
    changed = bundled ^ set(kept["packages"])
    if kept["mermaid"] != "@".join(mermaid_build(root)):
        changed.add("mermaid")
    if changed:
        raise Problem(
            f"{WEB_TEXTS} is not current for {', '.join(sorted(changed))}: "
            "run python3 scripts/release/third_party_notices.py --web"
        )
    if f"/{kept['mermaid']}/" not in (root / DIAGRAM_PANEL).read_text("utf-8"):
        raise Problem(f"{DIAGRAM_PANEL} names another Mermaid than {kept['mermaid']}")
    refused = REFUSED.keys() & bundled
    if refused:
        raise Problem(f"we don't ship {', '.join(sorted(refused))}")
    return kept["packages"]


def texts(root: Path) -> dict[str, list[str]]:
    """Each licence text of the bundled parts, and the parts it covers."""
    covered: dict[str, tuple[str, set[str]]] = {}

    def add(text: str, name: str) -> None:
        key = re.sub(r"\W+", " ", text).strip().lower()
        covered.setdefault(key, (text, set()))[1].add(name)

    apache = clean((root / APACHE_TEXT).read_bytes())
    add(apache, STANDARD_LIBRARY)
    for (name, _), package in crates(root).items():
        found = crate_texts(package)
        if may_use_apache(package["license"] or ""):
            add(apache, name)
        elif not found and name not in KEPT:
            raise Problem(
                f"the crate {name} ({package['license']}) has no licence text: "
                "put the one of its repository into licences/ and name it in KEPT"
            )
        for text in found:
            add(text, name)
    for name, part in web(root).items():
        if name in KEPT:
            continue
        if may_use_apache(part["licence"]):
            add(apache, name)
        for text in part["texts"]:
            add(text, name)
    for name, path in KEPT.items():
        add(clean((root / path).read_bytes()), name)
    return {text: sorted(names, key=str.lower) for text, names in covered.values()}


def self_test(root: Path) -> None:
    for licence in ("MIT/Apache-2.0", "(MIT OR Apache-2.0)", "Apache-2.0"):
        assert may_use_apache(licence), licence
    for licence in ("MIT", "", "ISC AND (Apache-2.0 OR ISC)", "MPL-2.0"):
        assert not may_use_apache(licence), licence

    places = {
        "": {},
        "node_modules/a": {"dependencies": {"b": "1", "@s/c": "1"}},
        "node_modules/a/node_modules/b": {"dependencies": {"@s/c": "1"}},
        "node_modules/b": {"dependencies": {"unused": "1"}},
        "node_modules/@s/c": {},
        "node_modules/unused": {},
    }
    assert set(closure({"packages": places}, ("a",))) == {
        "node_modules/a",
        "node_modules/a/node_modules/b",
        "node_modules/@s/c",
    }
    assert set(closure({"packages": places}, ("a",), frozenset(("b",)))) == {
        "node_modules/a",
        "node_modules/@s/c",
    }

    (root / "licences").mkdir(exist_ok=True)
    (root / "Makefile").write_text("MERMAID_PACKAGE := m\nMERMAID_VERSION := 1\n")
    names = [name for group in SHIPPED_WEB.values() for name in group]
    lock = {"packages": {f"node_modules/{name}": {"resolved": name} for name in names}}
    for path in SHIPPED_WEB:
        (root / path).parent.mkdir(parents=True, exist_ok=True)
        (root / path).write_text(json.dumps(lock))
    (root / DIAGRAM_PANEL).parent.mkdir(parents=True, exist_ok=True)
    for extra, url, expected in (
        ("m", "/m@1/", True),
        ("m", "/m@0/", False),
        ("elkjs", "/m@1/", False),
    ):
        (root / DIAGRAM_PANEL).write_text(url)
        kept = {
            "mermaid": "m@1",
            "mermaid packages": [extra],
            "packages": {name: {} for name in (*names, extra)},
        }
        (root / WEB_TEXTS).write_text(json.dumps(kept))
        try:
            accepted = bool(web(root))
        except Problem as problem:
            accepted = False
            assert "current" not in str(problem), problem
        assert accepted == expected, (extra, url)

    crate = root / "crate"
    (crate / "vendor").mkdir(parents=True)
    for name in ("LICENSE-MIT", "NOTICE", "vendor/COPYING", "licence.rs"):
        (crate / name).write_text(f"{name}\r\n")
    package = {
        "manifest_path": str(crate / "Cargo.toml"),
        "license": "MIT OR Apache-2.0",
        "license_file": None,
    }
    assert crate_texts(package) == ["NOTICE", "vendor/COPYING"]
    package["license"] = "MIT"
    assert crate_texts(package) == ["LICENSE-MIT", "NOTICE", "vendor/COPYING"]
