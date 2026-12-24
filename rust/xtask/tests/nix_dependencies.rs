// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! `nix/dependencies.json` fetches the crates `rust/*.rev` pins.

use std::collections::BTreeMap;
use std::path::Path;

#[test]
fn nix_fetches_the_pinned_crates() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let pins: BTreeMap<String, String> = std::fs::read_dir(root.join("rust"))
        .expect("the rust directory")
        .map(|entry| entry.expect("a directory entry").path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "rev"))
        .map(|path| {
            let name = path.file_stem().expect("a name").to_string_lossy();
            let pin = std::fs::read_to_string(&path).expect("a pin");
            (name.into_owned(), pin.trim().to_owned())
        })
        .collect();
    let text = std::fs::read_to_string(root.join("nix/dependencies.json")).expect("the Nix pins");
    let fetched: BTreeMap<String, serde_json::Value> =
        serde_json::from_str(&text).expect("the Nix pins are JSON");
    let fetched: BTreeMap<String, String> = fetched
        .into_iter()
        .map(|(name, source)| (name, source["rev"].as_str().unwrap_or_default().to_owned()))
        .collect();
    assert_eq!(
        fetched, pins,
        "update `rev` and `hash` in nix/dependencies.json; `nix store prefetch-file --unpack` prints the hash"
    );
}
