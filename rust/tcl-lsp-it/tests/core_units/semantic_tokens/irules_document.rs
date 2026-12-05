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

use super::*;
use tcl_dialect::model::{Family, SurfaceLayer};
use tcl_ide_tokens::semantic_tokens::standalone_token_analysis;
use tcl_ide_tokens::semantic_tokens::{TokenAnalysis, TokenHighlighter};
const IRULES_TOKENS: TokenHighlighter<'static> =
    TokenHighlighter::new(tcl_ide_f5::irules_tokens::IRULES_TOKEN_CONTRIBUTORS);

fn token_kind(name: &str) -> u32 {
    u32::try_from(
        legend_token_types()
            .iter()
            .position(|kind| *kind == name)
            .unwrap(),
    )
    .unwrap()
}
fn reg() -> CommandRegistry {
    CommandRegistry::build_default()
}
fn kinds(
    src: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: &CommandRegistry,
) -> Vec<u32> {
    IRULES_TOKENS
        .full(
            src,
            None,
            TokenAnalysis::Standalone(&standalone_token_analysis(src, dialect, registry.facts())),
        )
        .data
        .chunks(5)
        .map(|row| row[3])
        .collect()
}

#[test]
fn event_name_classified_as_event() {
    super::super::install_surfaces();
    let mut registry = CommandRegistry::build_default();
    registry.load_surface(SurfaceLayer::Core(Family::F5Irules, ""));
    let ks = kinds(
        "when HTTP_REQUEST {\n  set x 1\n}\n",
        tcl_dialect::DialectProfile::irules(),
        &registry,
    );
    assert!(
        ks.contains(&(token_kind("event"))),
        "expected an event token; got {ks:?}"
    );
}

#[test]
fn malformed_when_body_does_not_classify_an_event_declaration() {
    super::super::install_surfaces();
    let mut registry = CommandRegistry::build_default();
    registry.load_surface(SurfaceLayer::Core(Family::F5Irules, ""));
    for source in [
        "when HTTP_REQUEST bare_body\n",
        "when HTTP_REQUEST \"quoted body\"\n",
        "when HTTP_REQUEST { unterminated",
    ] {
        let ks = kinds(source, tcl_dialect::DialectProfile::irules(), &registry);
        assert!(
            !ks.contains(&(token_kind("event"))),
            "malformed declaration colored HTTP_REQUEST as an event: {source:?}; {ks:?}"
        );
    }
}

#[test]
fn bigip_object_ref_token_in_irules_body() {
    super::super::install_surfaces();
    let mut registry = CommandRegistry::build_default();
    registry.load_surface(SurfaceLayer::Core(Family::F5Irules, ""));
    // `pool web_pool` inside a multi-line `when` body → `object`.
    for dialect in ["f5-irules", "irules", "tcl-irule"] {
        let ks = kinds(
            "when HTTP_REQUEST {\n  pool web_pool\n}\n",
            tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
            &registry,
        );
        assert!(ks.contains(&(token_kind("object"))), "{dialect}: {ks:?}");
    }
}

#[test]
fn bigip_object_ref_not_emitted_in_plain_tcl() {
    super::super::install_surfaces();
    // The object overlay is iRules-only.
    let ks = kinds("when HTTP_REQUEST {\n  pool web_pool\n}\n", tcl(), &reg());
    assert!(!ks.contains(&(token_kind("object"))), "{ks:?}");
}

#[test]
fn is_event_name_matches_event_shape() {
    super::super::install_surfaces();
    let mut registry = CommandRegistry::build_default();
    registry.load_surface(SurfaceLayer::Core(Family::F5Irules, ""));
    let dialect = tcl_dialect::DialectProfile::irules();
    for (name, expected) in [
        ("HTTP_REQUEST", true),
        ("CLIENT_ACCEPTED", true),
        ("lowercase", false),
        ("X", false),
    ] {
        let source = format!("when {name} {{}}\n");
        let event = token_kind("event");
        assert_eq!(
            kinds(&source, dialect, &registry).contains(&event),
            expected,
            "{name}"
        );
        assert_eq!(
            IRULES_TOKENS
                .range(
                    &source,
                    tcl_ide_model::positions::LspRange {
                        start_line: 0,
                        start_character: 5,
                        end_line: 1,
                        end_character: 0,
                    },
                    None,
                    TokenAnalysis::Analysed(&source_shell_analysis(
                        &source,
                        dialect,
                        registry.facts()
                    ))
                )
                .data
                .as_chunks::<5>()
                .0
                .iter()
                .any(|row| row[3] == event),
            expected,
            "{name} in first-paint range"
        );
    }
}
