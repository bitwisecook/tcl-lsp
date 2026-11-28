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

//! Moved from `tcl-compiler/src/command_binding/source_transition_advice/source_publication_proposal.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::sync::Arc;
use tcl_compiler::analyser::ResolvedAnalysisInput;
use tcl_compiler::analyser::state::Analyser;
use tcl_compiler::analyser::types::AnalysisResult;

const TEMPLATE: &str = "proc helper {value} {string length $value}";
const CALL: &str = "[::helper $value]";

fn analyse(source: &str) -> AnalysisResult {
    let registry =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let point = tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_79);
    let profile = tcl_dialect::DialectProfile::projected_from_point(
        "logical-publication-proposal",
        &[],
        "Logical source publication proposal",
        point,
    )
    .intern();
    let context = tcl_registry::model::ingress::context_for_profile(profile)
        .with_command_store(registry.commands().snapshot().shared_registry());
    let input = ResolvedAnalysisInput::new(
        profile,
        profile,
        Arc::new(context),
        tcl_lexer::LexerConfig::for_profile(Some(profile)),
    );
    Analyser::new()
        .with_resolved_input(input)
        .analyse(source, profile.name)
}

#[test]
fn logical_publication_proposals_retain_timeline_occupants_and_constructor_selection() {
    crate::install_surfaces();
    for source in ["", "namespace eval N {proc helper {value} {return $value}}"] {
        let analysis = analyse(source);
        let proposal = tcl_compiler::source_graph::original_logical_publication_proposal(
            source, &analysis, TEMPLATE, CALL,
        )
        .expect("complete conditional root source proposal");
        assert_eq!(proposal.template().bytes(), TEMPLATE.as_bytes());
        assert_eq!(proposal.call().bytes(), CALL.as_bytes());
        assert!(proposal.matches_source(
            &tcl_lexer::SourceImage::document(source),
            analysis.resolved_input.as_ref().unwrap(),
        ));
        assert!(
            tcl_compiler::source_graph::original_logical_publication_proposal(
                &format!("#{source}"),
                &analysis,
                TEMPLATE,
                CALL,
            )
            .is_none()
        );
    }
    for source in [
        "proc helper {value} {return $value}",
        "interp alias {} helper {} string length",
        "proc helper {} {}; rename helper {}",
        "namespace eval N {proc ::helper {} {}; rename ::helper {}}",
        "namespace eval N {proc ::helper {} {}}; namespace delete N",
        "unknown_mutator",
        "proc string args {}",
        "rename string oldstring; rename oldstring string",
        "interp alias {} string {} list",
        "proc proc args {}",
    ] {
        let analysis = analyse(source);
        assert!(
            tcl_compiler::source_graph::original_logical_publication_proposal(
                source, &analysis, TEMPLATE, CALL,
            )
            .is_none(),
            "{source}"
        );
    }
    let analysis = analyse("");
    for (template, call) in [
        (
            "proc puts {value} {string length $value}",
            "[::puts $value]",
        ),
        (TEMPLATE, "[::other $value]"),
        (TEMPLATE, "[::helper $value] tail"),
        (TEMPLATE, "[::helper $value $other]"),
        ("proc helper {value} {string length [unknown]}", CALL),
        ("proc helper {value} {if 1 {string length $value}}", CALL),
        (
            "namespace eval N {}; proc N::helper {value} {return $value}",
            "[::N::helper $value]",
        ),
        (
            "proc helper {value} {string length $value}",
            "[::helper $value",
        ),
    ] {
        assert!(
            tcl_compiler::source_graph::original_logical_publication_proposal(
                "", &analysis, template, call,
            )
            .is_none(),
            "{template}: {call}"
        );
    }
    let mut missing = analysis;
    missing.resolved_input = None;
    assert!(
        tcl_compiler::source_graph::original_logical_publication_proposal(
            "", &missing, TEMPLATE, CALL,
        )
        .is_none()
    );
}

#[test]
fn logical_publication_proposals_keep_deferred_source_hazards_terminal() {
    crate::install_surfaces();
    for source in ["proc later {} {}", "proc later {} {return literal}"] {
        let analysis = analyse(source);
        assert!(
            tcl_compiler::source_graph::original_logical_publication_proposal(
                source, &analysis, TEMPLATE, CALL,
            )
            .is_some(),
            "{source}: complete retained deferred source"
        );
    }
    for source in [
        "proc later {} {proc ::helper {} {}}",
        "proc later {} {proc ::helper {} {}; rename ::helper {}}",
        "proc later {} {unknown_mutator}",
        "proc later {} $unavailable_body",
        "proc outer {} {proc later {} $unavailable_body}",
        "proc outer {} {uplevel 2 {proc ::helper {} {}}}",
        "proc outer {} {expr {[proc ::helper {} {}]}}",
    ] {
        let analysis = analyse(source);
        assert!(
            tcl_compiler::source_graph::original_logical_publication_proposal(
                source, &analysis, TEMPLATE, CALL,
            )
            .is_none(),
            "{source}"
        );
    }
}
