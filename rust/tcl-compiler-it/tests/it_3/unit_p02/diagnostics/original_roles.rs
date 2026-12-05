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

//! Moved from `tcl-compiler/src/analyser/diagnostics/original_roles.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use super::support::code_spans;
use tcl_core_types::DiagCode;
use tcl_diagnostics::analyser::RegistrySourceDiagnosticKind;
#[test]
fn original_channel_roles_keep_values_words_and_declaration_owners() {
    crate::install_surfaces();
    // Implementation ownership check; does not establish channel existence.
    // naming.diagnostic.original-channel-source-ownership
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-channel-source-ownership.md
    // Observed as the channel-literal finding (W126): a written literal
    // operand is reported on its own word, a variable word or an unknown
    // leading selector owns no operand, and an authored replacement of the
    // command withdraws the role.
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        assert_eq!(
            code_spans("puts {$literal} message", profile, DiagCode::W126),
            ["{$literal}"],
            "{profile}"
        );
        // An unknown first selector can change the optional flag layout.
        assert!(
            code_spans("puts ${channel} message", profile, DiagCode::W126).is_empty(),
            "{profile}"
        );
        assert!(
            code_spans(
                "puts -nonewline ${channel} message",
                profile,
                DiagCode::W126
            )
            .is_empty(),
            "{profile}"
        );
        assert_eq!(
            code_spans("puts -nonewline bogus message", profile, DiagCode::W126),
            ["bogus"],
            "{profile}"
        );
        assert!(
            code_spans(
                "proc puts {a b} {}\nputs invalid message",
                profile,
                DiagCode::W126
            )
            .is_empty(),
            "{profile}"
        );
    }
    let orphan = "# tcl-lsp: stub write_channel {channel:channel value}\nwrite_channel bogus hello";
    assert_eq!(
        code_spans(orphan, "tcl8.6", DiagCode::W126),
        [] as [&str; 0]
    );
    let source = "# tcl-lsp: stubs-begin\n# tcl-lsp: stub write_channel {channel:channel value}\n# tcl-lsp: stubs-end\nwrite_channel bogus hello";
    let result = crate::unit_support::builders::analyse(source, "tcl8.6");
    let found: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == DiagCode::W126)
        .collect();
    assert_eq!(found.len(), 1);
    assert_eq!(&source[found[0].span.as_range()], "bogus");
    assert!(matches!(
        found[0].subject(),
        Some(tcl_diagnostics::analyser::DiagnosticSubject::DeclaredSource(_))
    ));
}

#[test]
fn original_channel_diagnostics_preserve_typed_anchor_and_shadow_controls() {
    crate::install_surfaces();
    // naming.diagnostic.original-channel-source-ownership
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-channel-source-ownership.md
    for source in [
        "puts bogus hello",
        "puts {bogus} hello",
        "puts {$literal} hello",
        "rename puts output\noutput bogus hello",
    ] {
        let result = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl8.6");
        let diagnostic = result
            .diagnostics
            .iter()
            .find(|diagnostic| diagnostic.code == tcl_core_types::DiagCode::W126)
            .unwrap_or_else(|| panic!("missing channel diagnostic for {source}"));
        let expected = if source.contains("{$literal}") {
            "{$literal}"
        } else if source.contains("{bogus}") {
            "{bogus}"
        } else {
            "bogus"
        };
        assert_eq!(&source[diagnostic.span.as_range()], expected);
        assert_eq!(
            diagnostic.registry_source().unwrap().kind(),
            RegistrySourceDiagnosticKind::ChannelArgument
        );
    }
    for source in [
        "puts stdout hello",
        "puts stderr hello",
        "puts stdin hello",
        "puts {stdout} hello",
        "puts hello",
        "proc puts {a b} {}\nputs bogus hello",
    ] {
        let result = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl8.6");
        assert!(
            result
                .diagnostics
                .iter()
                .all(|diagnostic| diagnostic.code != tcl_core_types::DiagCode::W126),
            "{source}"
        );
    }
    // tclsh8.4.20/8.6.18/9.0.4: output hello raises can not find channel
    // named "bogus". The finding stays on the captured word, unfixed.
    let source = "interp alias {} output {} puts bogus\noutput hello";
    let result = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl8.6");
    let found = result
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == tcl_core_types::DiagCode::W126)
        .collect::<Vec<_>>();
    assert_eq!(found.len(), 1, "{:?}", result.diagnostics);
    assert_eq!(&source[found[0].span.as_range()], "bogus");
    assert_eq!(found[0].fixes.len(), 0);
    assert!(
        found[0]
            .message
            .contains("reached through the call at line 2")
    );
}
