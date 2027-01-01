#!/usr/bin/env python3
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
"""Keep the licence of every part we bundle with all that we ship.

`THIRD-PARTY-NOTICES.txt` has the copyright notices and licence terms of the
parts of Tcl and Tcllib in our programs, from the `vendor/tcl_*` directories and
the sources in `DERIVED`, and those of the crates, web packages and data that
`bundled_parts.py` collects.

Without an option the file is written again. `--check` reports a part without
its terms or notice, and a stale file. `--web` first fetches the texts of the
web packages from the npm registry; it needs `npm`, and is only needed when
`--check` asks for it.

`--packages` looks into release files (programs, `.wasm`, and zip-based packages
with the `.jar` files in them) for compiled code and Tcl's data. A package that
holds some must have `THIRD-PARTY-NOTICES.txt` in its top directory, and a
program on its own must contain the text.

    python3 scripts/release/third_party_notices.py [--check | --self-test | --web]
    python3 scripts/release/third_party_notices.py --packages FILE...
"""

from __future__ import annotations

import argparse
import base64
import io
import re
import sys
import tempfile
import textwrap
import zipfile
from collections.abc import Iterable, Iterator
from pathlib import Path

import bundled_parts
from bundled_parts import Problem

ROOT = Path(__file__).resolve().parents[2]
NAME = "THIRD-PARTY-NOTICES.txt"
TERMS = "license.terms"
VENDORED = ("rust/*/vendor/tcl_*", "runtime/rust/vendor/tcl_*")
CHARACTERS = "rust/tcl-core-types/src/characters/tables.rs"
PROCEDURES = "rust/tcl-cmd-core/src/script_library.rs"

# Sources that hold a part of Tcl among our own code, and whether we ship it.
# Each names its terms, `licences/<project>-<release>.terms`, or has them beside
# it. A `.copyright` file beside the terms holds a long list of notices.
DERIVED = {
    "runtime/rust/include/tcl.h": False,
    PROCEDURES: True,
    CHARACTERS: True,
    "rust/tcl-cshim/tests/c/pkga.c": False,
    "rust/tcl-regex/src/parser.rs": True,
    "rust/tcl-regex/tests/data/reg.test": False,
    "rust/tcl-registry/src/commands/tcl/mod.rs": True,
    "rust/tcl-registry/src/commands/tcllib/mod.rs": True,
}

# Licence files in the repository for things we don't ship.
NOT_SHIPPED = (
    "rust/tcl-compiler/tests/fixtures/",
    "rust/zed-query-check/vendor/",
)
# Our own, for the whole project or a part of it.
OWN = (
    "LICENSE",
    NAME,
    "editors/vscode/LICENSE.txt",
    "editors/zed/LICENSE",
    "rust/tcl-registry/src/traffic_map/LICENSE",
)

COPYRIGHT = re.compile(r"^\W*(Copyright (?:\(c\)|©) .*?)\s*$", re.MULTILINE)
TERMS_PATH = re.compile(r"licences/tcl(?:lib)?-[\d.]+\.terms")
RULE = "-" * 78
NOTHING = "no bundled parts"

INTRODUCTION = """\
Third-party notices

The tcl-lsp programs and packages contain the parts below, which are not covered
by tcl-lsp's own licence. Each program and package holds only some of them. The
paths are those of tcl-lsp's source, <https://github.com/bitwisecook/tcl-lsp>.

Where the authors of a part offer a choice of licences that has Apache-2.0 in
it, we use the part under Apache-2.0.

The source code of a crate is at https://crates.io/crates/NAME, and that of a web
package at https://www.npmjs.com/package/NAME. `Cargo.lock` and
`package-lock.json` in tcl-lsp's source name the versions. None of them is
modified, apart from unicode-segmentation, in `rust/vendor/`.

{rule}
Tcl and Tcllib, <https://www.tcl-lang.org/>
{rule}
""".format(rule="=" * 78)

OTHERS = """
{rule}
Crates, web packages and data
{rule}
""".format(rule="=" * 78)


def copyrights(text: str) -> list[str]:
    found = (
        re.sub(r"\s+", " ", line.replace("©", "(c)"))
        for line in COPYRIGHT.findall(text)
    )
    return [line for line in found if "bitwisecook" not in line]


def vendored(root: Path) -> list[Path]:
    return sorted(path for glob in VENDORED for path in root.glob(glob))


def terms_above(path: Path, top: Path) -> Path:
    """The nearest `license.terms` at or above `path`, no higher than `top`."""
    for directory in (path, *path.parents):
        if (directory / TERMS).is_file():
            return directory / TERMS
        if directory == top:
            break
    raise Problem(f"{path} has no {TERMS}")


def own_file(path: Path) -> bool:
    """Files we add to a vendored directory."""
    return path.name in ("README.md", "manifest.json", TERMS)


def parts(root: Path) -> Iterator[tuple[str, bool, set[Path], list[str]]]:
    """Each part of Tcl: its path, whether we ship it, its terms and notices."""
    for top in vendored(root):
        by_terms: dict[Path, list[str]] = {}
        for file in sorted(top.rglob("*")):
            if file.is_file() and not own_file(file):
                lines = copyrights(file.read_text("utf-8", "replace"))
                by_terms.setdefault(terms_above(file.parent, top), []).extend(lines)
        for terms, lines in by_terms.items():
            yield str(terms.parent.relative_to(root)), True, {terms}, lines
    for name, shipped in DERIVED.items():
        path = root / name
        text = path.read_text("utf-8")
        terms = {root / found for found in TERMS_PATH.findall(text)}
        if not terms:
            terms = {terms_above(path.parent, path.parent)}
        if missing := [str(path) for path in terms if not path.is_file()]:
            raise Problem(f"{name} names missing terms: {', '.join(missing)}")
        lines = copyrights(text)
        for path in terms:
            if (listed := path.with_suffix(".copyright")).is_file():
                lines += listed.read_text("utf-8").splitlines()
        if not lines:
            raise Problem(f"{name} has no copyright notice for the parts in it")
        yield name, shipped, terms, lines


def tcl_notices(root: Path) -> str:
    notices: set[str] = set()
    covered: dict[bytes, set[str]] = {}
    for name, shipped, terms, lines in parts(root):
        if shipped:
            notices.update(lines)
            for path in terms:
                covered.setdefault(path.read_bytes(), set()).add(name)
    out = [INTRODUCTION, "\n", "\n".join(sorted(notices)), "\n"]
    for text, names in covered.items():
        listed = "".join(f"  {name}\n" for name in sorted(names))
        out.append(f"\n{RULE}\nTerms for Tcl's parts in\n{listed}{RULE}\n\n")
        out.append(text.decode("utf-8"))
    return "".join(out)


def uncollected(root: Path, tracked: Iterable[str]) -> list[str]:
    """Licence files in the repository that the notices leave out."""
    return [
        name
        for name in tracked
        if bundled_parts.LICENCE_FILE.match(name.rpartition("/")[2])
        and Path(name).suffix not in bundled_parts.CODE
        and name not in OWN
        and name not in bundled_parts.KEPT.values()
        and not name.startswith(NOT_SHIPPED)
        and not name.startswith(("licences/", "rust/vendor/"))
        and not name.endswith(TERMS)
    ]


def render(root: Path) -> bytes:
    tracked = bundled_parts.run(["git", "ls-files"], root).splitlines()
    if left := uncollected(root, tracked):
        raise Problem(
            f"{', '.join(left)}: name it in KEPT of bundled_parts.py if we ship "
            "what it covers, or else in NOT_SHIPPED"
        )
    out = [tcl_notices(root), OTHERS]
    for text, names in bundled_parts.texts(root).items():
        listed = textwrap.fill(", ".join(names), 76, break_on_hyphens=False)
        out.append(f"\n{RULE}\n{listed}\n{RULE}\n\n{text}\n")
    return "".join(out).encode("utf-8")


def markers(root: Path) -> list[bytes]:
    """Bytes that show that a program holds data of Tcl."""
    found = set()

    def middle(text: bytes) -> None:
        found.add(text[len(text) // 2 :][:96])

    for top in vendored(root):
        by_directory: dict[Path, list[Path]] = {}
        for file in top.rglob("*"):
            if file.is_file() and not own_file(file):
                by_directory.setdefault(file.parent, []).append(file)
        for files in by_directory.values():
            middle(max(files, key=lambda file: file.stat().st_size).read_bytes())
    tables = (root / CHARACTERS).read_text("utf-8")
    for words in re.findall(r"_RUNS: \[u32; \d+\] = \[(.*?)\]", tables, re.DOTALL):
        packed = [int(word, 16) for word in re.findall(r"0x[0-9a-f]+", words)]
        found.add(b"".join(word.to_bytes(4, "little") for word in packed[40:64]))
    procedures = (root / PROCEDURES).read_text("utf-8")
    for body in re.findall(r'r#"(.*?)"#', procedures, re.DOTALL):
        middle(body.encode())
    return sorted(found)


def as_base64(data: bytes) -> Iterator[bytes]:
    """What `data` looks like inside a longer base64 text."""
    for skip in range(3):
        whole = (len(data) - skip) // 3 * 3
        yield base64.b64encode(data[skip : skip + whole])


def members(data: bytes) -> Iterator[tuple[str, bytes]]:
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        for name in archive.namelist():
            content = archive.read(name)
            if name.endswith(".jar"):
                yield from (
                    (f"{name}!{inner}", text) for inner, text in members(content)
                )
            else:
                yield name, content


def compiled(name: str, content: bytes) -> bool:
    """Whether this is a program of ours, which always has crates in it."""
    if name.endswith((".html", ".js")):
        return base64.b64encode(b"\0asm\1\0\0\0\1")[:10] in content
    windows = content[:2] == b"MZ" and b"PE\0\0" in content[:4096]
    return windows or content[:4] in (b"\x7fELF", b"\0asm", b"\xcf\xfa\xed\xfe")


def check_package(path: Path, notices: bytes, wanted: Iterable[bytes]) -> str:
    """What `path` holds of others.

    Raises `Problem` if the notices are missing, or for a part we don't ship.
    """
    data = path.read_bytes()
    binary = list(wanted)
    encoded = [text for marker in binary for text in as_base64(marker)]

    def holds_parts(name: str, content: bytes) -> bool:
        for part, marker in bundled_parts.REFUSED.items():
            if marker in content:
                raise Problem(f"{path.name}: {name} has {part}, which we don't ship")
        if compiled(name, content):
            return True
        seek = encoded if name.endswith((".html", ".js")) else binary
        return any(marker in content for marker in seek)

    if not zipfile.is_zipfile(path):
        if not holds_parts(path.name, data):
            return NOTHING
        if notices not in data:
            raise Problem(
                f"{path.name} holds bundled parts, but not the text of {NAME}"
            )
        return "holds bundled parts, and the notices"

    holders = []
    has_notices = False
    for name, content in members(data):
        if name.rpartition("/")[2] == NAME and name.count("/") <= 1:
            if content != notices:
                raise Problem(f"{path.name}: {name} is not the repository's {NAME}")
            has_notices = True
        elif holds_parts(name, content):
            holders.append(name)
    if holders and not has_notices:
        raise Problem(
            f"{path.name} has no {NAME}, but bundled parts: {', '.join(holders)}"
        )
    state = f"bundled parts in {len(holders)} files" if holders else NOTHING
    return state + (", and the notices" if has_notices else "")


def check_packages(root: Path, paths: list[Path]) -> int:
    notices = (root / NAME).read_bytes()
    wanted = markers(root)
    failed = 0
    for path in paths:
        try:
            print(f"ok: {path.name}: {check_package(path, notices, wanted)}")
        except Problem as problem:
            print(f"error: {problem}", file=sys.stderr)
            failed = 1
    return failed


def refuses(action, *arguments) -> bool:
    try:
        action(*arguments)
    except Problem:
        return True
    return False


WASM = b"\0asm\1\0\0\0\1" + bytes(99)


def self_test() -> int:
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        for name in DERIVED:
            path = root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(
                "// Copyright (c) 1998 One.\n// licences/tcl-8.4.20.terms\n"
            )
        (root / CHARACTERS).write_text(
            "// Copyright (c) 1998 One.\n// licences/tcl-8.4.20.terms\n"
            f"static V_RUNS: [u32; 99] = [{', '.join(hex(at * 99) for at in range(99))}];"
        )
        procedure = "proc old {a} {\n" + "    incr a\n" * 40 + "}"
        with (root / PROCEDURES).open("a") as source:
            source.write(f'const OLD: &str = r#"{procedure}"#;\n')
        (root / "licences").mkdir()
        (root / "licences/tcl-8.4.20.terms").write_text("old terms\n")
        assert "old terms" in tcl_notices(root)

        extra = root / "rust/any-crate/vendor/tcl_new"
        extra.mkdir(parents=True)
        data = bytes(range(32, 127)) * 4
        (extra / "data.txt").write_bytes(b"# Copyright \xc2\xa9 2020 Two\n" + data)
        assert refuses(tcl_notices, root), "a new vendored directory went unnoticed"
        (extra / TERMS).write_text("new terms\n")
        notices = tcl_notices(root).encode()
        for text in (b"Copyright (c) 2020 Two", b"old terms", b"new terms", b"tcl_new"):
            assert text in notices, text
        (root / "rust/tcl-regex/src/parser.rs").write_text(
            "// licences/tcl-8.4.20.terms\n"
        )
        assert refuses(tcl_notices, root), "a missing copyright notice went unnoticed"

        wanted = markers(root)
        program = b"\0" + (extra / "data.txt").read_bytes()
        words = b"".join((at * 99).to_bytes(4, "little") for at in range(99))

        def package(name: str, files: dict[str, bytes]) -> Path:
            with zipfile.ZipFile(root / name, "w") as archive:
                for member, content in files.items():
                    archive.writestr(member, content)
            return root / name

        def single(content: bytes) -> Path:
            (root / "program").write_bytes(content)
            return root / "program"

        page = b"<script>" + base64.b64encode(program) + b"</script>"
        jar = package("a.jar", {"studio/index.html": page}).read_bytes()
        for files in (
            {"x/server/tool": program},
            {"x/server/tool": words},
            {"x/server/tool": procedure.encode()},
            {"x/index.html": page},
            {"x/lib/a.jar": jar},
            {"x/server/tool": b"\x7fELF" + bytes(99)},
            {"x/server/tool.exe": b"MZ" + bytes(99) + b"PE\0\0"},
            {"x/tool.wasm": WASM},
            {"x/tool.js": b"load('" + base64.b64encode(WASM) + b"')"},
        ):
            bad = package("bad.zip", files)
            assert refuses(check_package, bad, notices, wanted), files.keys()
            hidden = package("hidden.zip", files | {f"x/y/{NAME}": notices})
            assert refuses(check_package, hidden, notices, wanted), files.keys()
            stale = package("stale.zip", files | {f"x/{NAME}": b"old"})
            assert refuses(check_package, stale, notices, wanted), files.keys()
            good = package("good.zip", files | {f"x/{NAME}": notices})
            assert check_package(good, notices, wanted).endswith("the notices")
        for content in bundled_parts.REFUSED.values():
            bad = package("bad.zip", {"x/a.js": content, f"x/{NAME}": notices})
            assert refuses(check_package, bad, notices, wanted), content
            assert refuses(check_package, single(content), notices, wanted), content
        plain = package("plain.zip", {"plugin.py": b"pass"})
        assert check_package(plain, notices, wanted) == NOTHING
        assert refuses(check_package, single(program), notices, wanted)
        check_package(single(program + notices), notices, wanted)
        check_package(single(b"nothing"), notices, wanted)
        assert refuses(check_package, single(WASM), notices, wanted)
        check_package(single(WASM + notices), notices, wanted)

        assert uncollected(
            root,
            ["LICENSE", "a/licences.rs", "rust/vendor/a/LICENSE", "a/LICENSE-MIT"],
        ) == ["a/LICENSE-MIT"]
        bundled_parts.self_test(root)
    print("self-test: ok")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument(
        "--check", action="store_true", help="report drift instead of writing"
    )
    mode.add_argument(
        "--packages", nargs="+", type=Path, metavar="FILE", help="check release files"
    )
    mode.add_argument(
        "--self-test", action="store_true", help="run this script's own tests"
    )
    mode.add_argument(
        "--web", action="store_true", help="fetch the web packages' texts first"
    )
    args = parser.parse_args()
    if args.self_test:
        return self_test()
    if args.packages:
        return check_packages(ROOT, args.packages)
    try:
        if args.web:
            bundled_parts.write_web(ROOT)
        text = render(ROOT)
    except Problem as problem:
        print(f"error: {problem}", file=sys.stderr)
        return 1
    output = ROOT / NAME
    if not args.check:
        output.write_bytes(text)
    elif not output.is_file() or output.read_bytes() != text:
        print(f"drift: {NAME}: run python3 scripts/release/{Path(__file__).name}")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
