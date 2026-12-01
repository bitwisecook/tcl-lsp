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

//! Moved from `tcl-compiler/src/analyser/interp_visibility/tests.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::Analyser;

use tcl_compiler::analyser::*;
use tcl_lexer::Span;

use std::collections::BTreeMap;
use std::sync::Arc;
use tcl_compiler::analyser::ResolvedAnalysisInput;

use tcl_compiler::signature_scan::scope::SignatureSourceNameInput;
use tcl_core_types::ByteCommandSlot;
use tcl_core_types::NameBytes;
use tcl_lexer::NativeWord;
use tcl_lexer::SourceImage;
use tcl_names::namespace::SignatureNamespaceScope;
use tcl_names::word::SignatureSourceNameKey;
use tcl_syntax::naming::NamePolicyProtocol;
use tcl_syntax::naming::NativeNameContext;
use tcl_syntax::naming::NativeNameProtocol;
use tcl_syntax::naming::NativeNameQualification;

use tcl_compiler::command_binding::SourceCommandTransitionObligation;
use tcl_compiler::registry_invocation::source_structure::OriginalRegistrySource;

fn subjects(
    result: &tcl_compiler::analyser::AnalysisResult,
) -> Vec<&ConditionalInterpreterVisibilitySubject> {
    result
        .diagnostics
        .iter()
        .filter_map(tcl_compiler::analyser::Diagnostic::conditional_interpreter_visibility)
        .collect()
}

#[test]
fn original_child_script_positions_retain_list_values_and_reference_timing() {
    crate::install_surfaces();
    // naming.source.original-structured-script-timing
    // docs/design/analysis/name-resolution-proofs/original-structured-script-timing.md
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        for body in [
            "uplevel [list source b.tcl]",
            "uplevel [list source {a b.tcl}]",
            "uplevel [list source [list b.tcl]]",
        ] {
            let source = format!("interp create -safe s; interp eval s {{{body}}}");
            let analysis = Analyser::new().analyse(&source, dialect);
            let observed = subjects(&analysis);
            assert_eq!(
                observed.len(),
                1,
                "{dialect} {body}: {:?}",
                analysis.diagnostics
            );
            assert_eq!(observed[0].name_input().bytes(), b"source");
            assert_eq!(observed[0].original_words().len(), 3);
            assert!(observed[0].matches_source(
                &SourceImage::document(&source),
                analysis.resolved_input.as_ref().unwrap()
            ));
            assert!(
                observed[0].original_words()[1].span().start()
                    > u32::try_from(source.find("uplevel").unwrap()).unwrap()
            );
        }
        for body in [
            "uplevel [list $head b.tcl]",
            "uplevel [lindex {source b.tcl} 0]",
            "proc list args {return data}; uplevel [list source b.tcl]",
            "set data [list source b.tcl]",
            "trace remove variable x write [list exec ls]",
            "trace add $kind x write [list exec ls]",
        ] {
            let source = format!("interp create -safe s; interp eval s {{{body}}}");
            let analysis = Analyser::new().analyse(&source, dialect);
            assert!(
                subjects(&analysis).is_empty(),
                "{dialect} {body}: {:?}",
                analysis.diagnostics
            );
        }
    }
}

#[test]
fn original_created_handle_visibility_uses_the_same_child_source_snapshot() {
    crate::install_surfaces();
    // naming.interpreter.original-created-handle-source-body
    // docs/design/analysis/name-resolution-proofs/interpreter-original-created-handle-source-body.md
    let handle = "interp create -safe s; s eval {source a.tcl}";
    let path = "interp create -safe s; interp eval s {source a.tcl}";
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let by_handle = Analyser::new().analyse(handle, dialect);
        let by_path = Analyser::new().analyse(path, dialect);
        assert_eq!(
            subjects(&by_handle).len(),
            1,
            "{dialect}: {:?}",
            by_handle.diagnostics
        );
        assert_eq!(
            subjects(&by_path).len(),
            1,
            "{dialect}: {:?}",
            by_path.diagnostics
        );
        assert_eq!(subjects(&by_handle)[0].slot(), subjects(&by_path)[0].slot());
        assert_eq!(
            subjects(&by_handle)[0].obligations(),
            subjects(&by_path)[0].obligations()
        );
        assert!(subjects(&by_handle)[0].matches_source(
            &SourceImage::document(handle),
            by_handle.resolved_input.as_ref().unwrap()
        ));
        assert_eq!(by_handle.source_targets.len(), 1);
        assert!(
            by_handle.source_targets[0]
                .original_interpreter_source_load
                .is_some()
        );
    }
    for source in [
        "interp create -safe s; rename s moved; s eval {source a.tcl}",
        "interp create -safe s; rename s moved; interp delete s; moved eval {source a.tcl}",
        "interp create -safe s; rename s moved; rename moved {}; moved eval {source a.tcl}",
        "interp create -safe s; mystery; s eval {source a.tcl}",
        "interp create -safe s; proc s args {}; s eval {source a.tcl}",
    ] {
        let result = Analyser::new().analyse(source, "tcl8.6");
        assert!(
            subjects(&result).is_empty(),
            "{source}: {:?}",
            result.diagnostics
        );
    }
}

#[test]
fn original_moved_handle_visibility_uses_the_original_child_path() {
    crate::install_surfaces();
    // naming.interpreter.original-created-handle-source-body
    // docs/design/analysis/name-resolution-proofs/interpreter-original-created-handle-source-body.md
    // Independent CLI observations: naming.interpreter.original-created-parent-command-move
    // docs/design/analysis/name-resolution-proofs/interpreter-original-created-parent-command-move.md
    for source in [
        "interp create -safe s; rename s moved; moved eval {source a.tcl}",
        "interp create -safe s; rename s first; rename first second; second eval {source a.tcl}",
        "interp create -safe s; namespace eval N {}; rename s ::N::held; ::N::held eval {source a.tcl}",
    ] {
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
            let result = Analyser::new().analyse(source, dialect);
            assert_eq!(subjects(&result).len(), 1, "{dialect}: {source}");
            assert_eq!(result.source_targets.len(), 1);
            let subject = subjects(&result)[0];
            assert!(subject.matches_source(
                &SourceImage::document(source),
                result.resolved_input.as_ref().unwrap()
            ));
            assert_eq!(subject.name_input().bytes(), b"source");
        }
    }
}

#[test]
fn original_child_visibility_is_scoped_conditional_and_retains_possible_source_edges() {
    crate::install_surfaces();
    // Implementation contract: naming.interpreter.original-source-visibility-advice
    // docs/design/analysis/name-resolution-proofs/interpreter-original-source-visibility-advice.md
    // Empirical C source controls: naming.interpreter.safe-visibility-source-controls
    // docs/design/analysis/name-resolution-proofs/interpreter-safe-visibility-source-controls.md
    // These assertions test source projections. CLI observations do not
    // supply a hidden allocation, entered interpreter or selected call.
    let source =
        "interp create -safe s\ninterp eval s {source a.tcl; ::source b.tcl; ::::source c.tcl}";
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let result = Analyser::new().analyse(source, dialect);
        let subjects = subjects(&result);
        assert_eq!(subjects.len(), 3, "{dialect}: {:?}", result.diagnostics);
        assert_eq!(result.source_targets.len(), 3, "{dialect}");
        let input = result.resolved_input.as_ref().unwrap();
        for target in &result.source_targets {
            let original = target.original_interpreter_source_load.as_ref().unwrap();
            assert!(original.matches_source(&SourceImage::document(source), input));
            assert_eq!(original.original_words().len(), 2);
            assert_eq!(original.path_word(), &original.original_words()[1]);
            assert!(!original.matches_source(&SourceImage::document("source foreign.tcl"), input));
        }
        for subject in subjects {
            assert!(subject.matches_source(&SourceImage::document(source), input));
            assert!(subject.slot().namespace.is_root());
            assert_eq!(subject.slot().simple.as_bytes(), b"source");
            assert_eq!(subject.obligations().len(), 6);
            assert_eq!(
                subject.original_words().first().unwrap().span(),
                subject.name_input().original_word_key().unwrap().span()
            );
        }
    }
    let jim = Analyser::new().analyse(source, "jimtcl");
    assert!(
        subjects(&jim).is_empty(),
        "Jim does not inherit the C child surface"
    );
}

#[test]
fn original_child_visibility_preserves_literal_colon_and_independent_allocations() {
    crate::install_surfaces();
    // Implementation contract: naming.interpreter.original-source-visibility-advice
    // docs/design/analysis/name-resolution-proofs/interpreter-original-source-visibility-advice.md
    // Exact colon and hidden/visible allocation CLI controls are recorded
    // in interpreter-safe-visibility-source-controls.md. This source ledger
    // remains conditional and never replaces an actual hidden-slot gate.
    let source = "interp create -safe s\ninterp eval s {proc :source {} {return literal}; namespace eval :ns {proc source {} {return scoped}}; :source; :ns::source; source a.tcl}\ninterp expose s source :visible\ninterp eval s {:visible a.tcl; source b.tcl}";
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let result = Analyser::new().analyse(source, dialect);
        assert_eq!(
            subjects(&result).len(),
            2,
            "{dialect}: {:?}",
            result.diagnostics
        );
        assert!(
            subjects(&result)
                .iter()
                .all(|subject| subject.name_input().bytes() == b"source")
        );
    }
    let source = "interp create -safe s\ninterp eval s {proc source {} {return visible}; source}\ninterp expose s source :original\ninterp eval s {source; :original a.tcl; rename source {}; source b.tcl}";
    let result = Analyser::new().analyse(source, "tcl8.6");
    assert_eq!(subjects(&result).len(), 1, "{:?}", result.diagnostics);
    assert_eq!(subjects(&result)[0].name_input().bytes(), b"source");
}

#[test]
fn original_child_lambda_visibility_uses_its_own_literal_namespace() {
    crate::install_surfaces();
    // Implementation contract: naming.interpreter.original-source-visibility-advice
    // docs/design/analysis/name-resolution-proofs/interpreter-original-source-visibility-advice.md
    // Independent original source controls: naming.procedure.original-root-and-colon-holder-publication
    // docs/design/analysis/name-resolution-proofs/procedure-original-root-and-colon-holder-publication.md
    // This checks a retained original literal lambda and source lookup
    // premises, never an entered lambda or runtime namespace allocation.
    let source = "interp create -safe s\ninterp eval s {namespace eval :ns {proc source {} {return local}; apply {{} {source a.tcl} :ns}; apply {{} {source b.tcl}}}}";
    for dialect in ["tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let result = Analyser::new().analyse(source, dialect);
        let visibility = subjects(&result);
        // C85 publishes the procedure in reparsed ns, matching Apply's
        // independently ::-prefixed :ns. C86+ publishes it in :ns while
        // Apply still selects ns, so both original source calls may miss.
        let expected = if dialect == "tcl8.5" {
            vec!["source b.tcl"]
        } else {
            vec!["source a.tcl", "source b.tcl"]
        };
        let actual = visibility
            .iter()
            .map(|subject| {
                subject
                    .name_input()
                    .original_word_key()
                    .unwrap()
                    .span()
                    .start()
            })
            .collect::<Vec<_>>();
        let expected = expected
            .iter()
            .map(|text| u32::try_from(source.find(text).unwrap()).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(actual, expected, "{dialect}");
    }
    let shadow = "interp create -safe s\ninterp eval s {proc apply {args} {return}; apply {{} {source data.tcl}}}";
    let result = Analyser::new().analyse(shadow, "tcl8.6");
    assert!(
        subjects(&result).is_empty(),
        "a source-defined callable supplies no Apply schema"
    );
}
