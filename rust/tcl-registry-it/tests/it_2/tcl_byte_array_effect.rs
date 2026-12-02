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

use tcl_registry::byte_array_effect::*;
use tcl_registry::{CommandRegistry, TclType};
#[test]
fn string_subcommand_effects_are_classified() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    let string = reg.get("string").expect("string command");
    let effect = |sub: &str| {
        string
            .resolve_subcommand(sub)
            .unwrap_or_else(|| panic!("no string subcommand {sub}"))
            .byte_array_effect
    };
    // Byte-array-transparent (verified vs tclsh 8.6.14 and the 9.0.1
    // sources).
    for sub in ["range", "index", "reverse"] {
        assert_eq!(effect(sub), ByteArrayEffect::Transparent, "string {sub}");
    }
    // Coerce the byte array to a character string. `trim`/`trimleft`/
    // `trimright` were reclassified from `Transparent`: whenever they
    // actually trim they build a fresh string in both 8.6 and 9.0
    // (`Tcl_NewStringObj` in `StringTrimCmd` / `INST_STR_TRIM`).
    for sub in [
        "map",
        "replace",
        "insert",
        "cat",
        "repeat",
        "trim",
        "trimleft",
        "trimright",
    ] {
        assert_eq!(effect(sub), ByteArrayEffect::Coerces, "string {sub}");
    }
    // Case-fold mangles the bytes directly.
    for sub in ["tolower", "toupper", "totitle"] {
        assert_eq!(effect(sub), ByteArrayEffect::CaseFolds, "string {sub}");
    }
    // `length` reads the byte count without deriving a new string.
    assert_eq!(effect("length"), ByteArrayEffect::None);
}
#[test]
fn whole_command_coercers_are_classified() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    for cmd in [
        "format", "subst", "regsub", "join", "concat", "split", "append",
    ] {
        assert_eq!(
            reg.get(cmd).unwrap().byte_array_effect,
            ByteArrayEffect::Coerces,
            "{cmd}",
        );
    }
}
/// Drift guard: the registry-derived S110 source / encoder / re-binarifier
/// / append-style sets must match the same commands a hardcoded-by-name
/// compiler check would flag. Scans **every** spec and subcommand in the
/// default registry so a stray stamping elsewhere fails here, not in a
/// shimmer regression.
#[test]
fn s110_registry_sets_match_legacy_hardcoded_behaviour() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    let mut sources: Vec<String> = Vec::new();
    let mut encoders: Vec<String> = Vec::new();
    let mut rebinarifiers: Vec<(String, u8)> = Vec::new();
    let mut append_style: Vec<&str> = Vec::new();
    for name in reg.command_names() {
        for spec in reg.specs(name) {
            if spec.return_type == Some(TclType::ByteArray) {
                sources.push(name.to_owned());
            }
            if spec.byte_array_effect == ByteArrayEffect::Encodes {
                encoders.push(name.to_owned());
            }
            if let ByteArrayEffect::Rebinarifies { value_arg } = spec.byte_array_effect {
                rebinarifiers.push((name.to_owned(), value_arg));
            }
            // The pass's generic `append` rule: a read-modify-write
            // variable target with a corrupting command-level effect.
            if spec.byte_array_effect.corrupts()
                && spec
                    .traits
                    .contains(tcl_registry::Traits::READS_BEFORE_WRITE)
                && spec.assigns_variable_at.is_some()
            {
                append_style.push(spec.name);
            }
            for sub in spec.subcommands {
                if sub.return_type == Some(TclType::ByteArray) {
                    sources.push(format!("{name} {}", sub.name));
                }
                if sub.byte_array_effect == ByteArrayEffect::Encodes {
                    encoders.push(format!("{name} {}", sub.name));
                }
                if let ByteArrayEffect::Rebinarifies { value_arg } = sub.byte_array_effect {
                    rebinarifiers.push((format!("{name} {}", sub.name), value_arg));
                }
            }
        }
    }
    sources.sort_unstable();
    sources.dedup();
    encoders.sort_unstable();
    rebinarifiers.sort_unstable();
    append_style.sort_unstable();
    append_style.dedup();
    // The legacy pass hardcoded exactly these binary sources
    // (`binary format` / `binary decode` / `encoding convertto`).
    assert_eq!(
        sources,
        ["binary decode", "binary format", "encoding convertto"],
        "S110 byte-array sources drifted",
    );
    // … special-cased exactly `encoding convertto` as the double-encoder …
    assert_eq!(encoders, ["encoding convertto"], "S110 encoders drifted");
    // … re-binarified exactly `binary scan $v` (value at sub-relative 0);
    // `binary encode <fmt> <data>` (value at sub-relative 1) carries the
    // same in-place conversion in C Tcl and is stamped alongside.
    assert_eq!(
        rebinarifiers,
        [
            ("binary encode".to_owned(), 1),
            ("binary scan".to_owned(), 0)
        ],
        "S110 re-binarifiers drifted",
    );
    // … and hardcoded exactly `append` as the variable-target coercer.
    assert_eq!(append_style, ["append"], "S110 append-style set drifted");
}
