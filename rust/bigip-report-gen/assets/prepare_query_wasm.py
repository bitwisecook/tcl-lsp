# tcl-lsp — a language server and toolchain for Tcl
# SPDX-License-Identifier: AGPL-3.0-or-later

"""Stage the pinned query console assets for native, browser and Python builds."""

import hashlib
import json
import shutil
from pathlib import Path
from tempfile import TemporaryDirectory
from urllib.request import urlopen

ASSETS = Path(__file__).resolve().parent
RELEASES = "https://github.com/bitwisecook/bigip-report/releases/download/"


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        while chunk := stream.read(1024 * 1024):
            digest.update(chunk)
    return digest.hexdigest()


def prepare(name: str, pin: dict[str, str]) -> None:
    destination = ASSETS / name
    expected = pin["sha256"]
    if destination.is_file() and sha256(destination) == expected:
        return

    url = pin["url"]
    if not url.startswith(RELEASES):
        raise ValueError(f"{name} must be pinned to a bigip-report release asset")

    print(f"Downloading {name} from the pinned bigip-report release", flush=True)
    with TemporaryDirectory(dir=ASSETS) as temporary:
        candidate = Path(temporary) / name
        with urlopen(url, timeout=60) as source, candidate.open("wb") as target:
            shutil.copyfileobj(source, target)
        actual = sha256(candidate)
        if actual != expected:
            raise ValueError(
                f"{name}: expected SHA-256 {expected}, downloaded {actual}"
            )
        if not destination.is_file() or sha256(destination) != expected:
            try:
                candidate.replace(destination)
            except PermissionError:
                # Another build may have installed the verified file and opened it.
                if not destination.is_file() or sha256(destination) != expected:
                    raise


def main() -> None:
    pins = json.loads((ASSETS / "f5query-wasm.lock.json").read_text(encoding="utf-8"))
    for name in ("f5query_wasm.js", "f5query_wasm_bg.wasm"):
        prepare(name, pins[name])


if __name__ == "__main__":
    main()
