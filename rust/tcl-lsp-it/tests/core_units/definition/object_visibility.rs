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

use tcl_diagnostics::analyser::{Analyser, AnalysisResult};
use tcl_ide_names::object_dispatch::{ExternalObjectDispatchMask, object_dispatch_mask};
use tcl_ide_nav::definition::definition;
use tcl_lexer::LineIndex;

fn analyse(source: &str) -> AnalysisResult {
    Analyser::new().analyse(source, "tcl8.6")
}

fn external_mask_at(
    source: &str,
    analysis: &AnalysisResult,
    selector: &str,
) -> ExternalObjectDispatchMask {
    let cursor = u32::try_from(source.rfind(selector).unwrap()).unwrap();
    let position = LineIndex::new(source).position_at_utf16(cursor, source);
    object_dispatch_mask(analysis, source, position.line, position.character.get())
}

/// `[self] m` / `[self object] m` is `TclOO`'s own
/// same-object dispatch idiom — `self`, called with no argument (or the
/// explicit `object` word), returns the current object's own command
/// name. It reaches the enclosing class exactly like `my` does, but
/// through a bracketed command substitution rather than a bareword
/// dispatch keyword. Shared by both spellings' tests below.
fn assert_self_bracket_dispatch_resolves_like_my(head: &str) {
    let src = format!(
        "oo::class create C {{\n    method animTick {{}} {{ return 1 }}\n    method anim {{}} {{ {head} animTick }}\n}}\n"
    );
    let call_col = u32::try_from(src.lines().nth(2).unwrap().find("animTick").unwrap()).unwrap();
    let locs = definition(&src, 2, call_col, &analyse(&src));
    assert_eq!(locs.len(), 1, "{locs:?} (head={head:?})");
    assert_eq!(locs[0].start_line, 1);
}

/// The line each version resolves the `nth` occurrence of `word` to.
fn method_body_definition_lines(src: &str, word: &str, nth: usize) -> Vec<Vec<u32>> {
    let offset = src.match_indices(word).nth(nth).unwrap().0;
    let line = u32::try_from(src[..offset].matches('\n').count()).unwrap();
    let column = u32::try_from(offset - src[..offset].rfind('\n').map_or(0, |at| at + 1)).unwrap();
    ["tcl8.6", "tcl9.0", "tcl9.1"]
        .into_iter()
        .map(|version| {
            let analysis = Analyser::new().analyse(src, version).clone();
            definition(src, line, column, &analysis)
                .iter()
                .map(|range| range.start_line)
                .collect()
        })
        .collect()
}

#[test]
fn original_external_visibility_keeps_variable_and_object_names_separate_from_self_dispatch() {
    crate::install_surfaces();
    // naming.core.original-dispatch-region-context
    // docs/design/analysis/name-resolution-proofs/core-original-dispatch-region-context.md
    for (construction, receiver) in [
        ("C create my", "my"),
        ("set my [C new]", "$my"),
        ("C create {[self]}", "{[self]}"),
    ] {
        for (method, expected) in [
            ("Hidden", ExternalObjectDispatchMask::Native),
            ("visible", ExternalObjectDispatchMask::Clear),
        ] {
            let source = format!(
                "oo::class create C {{}}; {construction}; oo::objdefine {receiver} {{method {method} {{}} {{}}}}; {receiver} {method}"
            );
            let analysis = Analyser::new().analyse(&source, "tcl8.6");
            assert!(
                analysis.original_object_configurations().next().is_some(),
                "{source}"
            );
            assert_eq!(
                external_mask_at(&source, &analysis, method),
                expected,
                "{source}"
            );
            assert_eq!(expected.withholds_workspace_fallback(), method == "Hidden");
        }
    }
}

#[test]
fn original_internal_visibility_uses_the_selected_receiver_local_head() {
    crate::install_surfaces();
    // naming.core.original-dispatch-region-context
    // docs/design/analysis/name-resolution-proofs/core-original-dispatch-region-context.md
    let source = "proc my args {return DECOY}; oo::class create C {method Hidden {} {}; method run {} {my Hidden}}; C create obj; obj run";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    assert_eq!(
        external_mask_at(source, &analysis, "Hidden}"),
        ExternalObjectDispatchMask::Clear
    );
    assert!(!external_mask_at(source, &analysis, "Hidden}").withholds_workspace_fallback());
}

#[test]
fn original_external_self_visibility_requires_its_own_entry_after_internal_dispatch() {
    crate::install_surfaces();
    // naming.core.original-dispatch-region-context
    // docs/design/analysis/name-resolution-proofs/core-original-dispatch-region-context.md
    // Measured EXTERNAL_SELF_UNEXPORTED in native_method_visibility/v2
    // rejects on C8.6/C9. UNEXPORT_FULL_INTERNAL uses actual my dispatch.
    // C9 EXTERNAL_SELF_PRIVATE is a separate declaring-class scope rule,
    // not evidence that an unexported entry is externally callable.
    for dialect in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        for (head, method, expected) in [
            ("my", "Hidden", ExternalObjectDispatchMask::Clear),
            ("[self]", "Hidden", ExternalObjectDispatchMask::Native),
            ("[self]", "visible", ExternalObjectDispatchMask::Clear),
        ] {
            let source = format!(
                "oo::class create C {{method {method} {{}} {{}}; method invoke {{}} {{{head} {method}}}}}; C create c; c invoke"
            );
            let analysis = Analyser::new().analyse(&source, dialect);
            assert_eq!(
                external_mask_at(&source, &analysis, &format!("{method}}}")),
                expected,
                "{dialect}: {source}"
            );
        }
        let deferred = "oo::class create C {method Hidden {} {}; method invoke {} {[self] Hidden}}";
        let analysis = Analyser::new().analyse(deferred, dialect);
        assert_eq!(
            external_mask_at(deferred, &analysis, "Hidden}}"),
            ExternalObjectDispatchMask::Unavailable,
            "source self identity cannot donate a missing actual method entry"
        );
    }
}

#[test]
fn original_source_visibility_keeps_full_lexer_input_and_conditional_mask_purpose() {
    crate::install_surfaces();
    // naming.core.original-dispatch-region-context
    // docs/design/analysis/name-resolution-proofs/core-original-dispatch-region-context.md
    let source = "\u{feff}oo::class create C {method m {} {}}; set my [C new]; oo::objdefine $my {unexport m}; $my m";
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let config = tcl_lexer::LexerConfig {
        leading_bom: tcl_lexer::LeadingBom::Skip,
        ..tcl_lexer::LexerConfig::for_profile(Some(profile))
    };
    let input = tcl_model::input::ResolvedAnalysisInput::new(profile, profile, context, config);
    let mut analysis = Analyser::new()
        .with_resolved_input(input.clone())
        .analyse(source, "presentation label");
    assert_eq!(analysis.body_lexer_config, Some(config));
    assert!(
        analysis
            .object_member_state
            .get("my")
            .is_some_and(|states| { states.iter().any(|state| state.unexports.contains("m")) })
    );
    assert!(
        analysis.original_object_configurations().next().is_none(),
        "source advice cannot invent a Native allocation"
    );
    assert_eq!(
        external_mask_at(source, &analysis, "m"),
        ExternalObjectDispatchMask::ConditionalSource
    );
    analysis.dialect = "jim".into();
    assert_eq!(
        external_mask_at(source, &analysis, "m"),
        ExternalObjectDispatchMask::ConditionalSource
    );
    let other_namespace = "oo::class create C {method m {} {}}; set my [C new]; oo::objdefine $my {unexport m}; namespace eval other {set my [C new]; $my m}";
    let other = Analyser::new()
        .with_resolved_input(input)
        .analyse(other_namespace, "presentation label");
    assert!(other.object_member_state.contains_key("my"));
    let mask = external_mask_at(other_namespace, &other, "m}");
    assert_eq!(mask, ExternalObjectDispatchMask::Unavailable);
    assert!(mask.withholds_workspace_fallback());
}

#[test]
fn original_external_visibility_withholds_populated_unavailable_stale_and_foreign_input() {
    crate::install_surfaces();
    // naming.core.original-dispatch-region-context
    // docs/design/analysis/name-resolution-proofs/core-original-dispatch-region-context.md
    let source = "oo::class create C {}; C create obj; oo::objdefine obj {method visible {} {return VISIBLE}}; obj visible";
    let baseline = Analyser::new().analyse(source, "tcl8.6");
    assert!(baseline.original_object_configurations().next().is_some());
    assert_eq!(
        external_mask_at(source, &baseline, "visible"),
        ExternalObjectDispatchMask::Clear
    );
    let input = baseline.resolved_input.as_ref().unwrap();
    let older =
        tcl_registry::model::ingress::resolve_environment("tcl8.4").default_context_registry();
    let older_same_store = std::sync::Arc::new(
        older.with_command_store(
            input
                .context_registry()
                .commands()
                .snapshot()
                .shared_registry(),
        ),
    );
    for unavailable in vec![
        {
            let mut next = baseline.clone();
            next.resolved_input = None;
            next
        },
        {
            let mut next = baseline.clone();
            next.analysis_context_unavailable = Some(tcl_registry::model::OverlayMiss {
                environment: "tcl8.6".into(),
                overlay: 999,
            });
            next
        },
        {
            let mut next = baseline.clone();
            next.body_lexer_config.as_mut().unwrap().strict_quoting =
                !input.lexer_config().strict_quoting;
            next
        },
        {
            let mut next = baseline.clone();
            next.resolved_input = Some(tcl_model::input::ResolvedAnalysisInput::new(
                input.analyser_profile(),
                input.unit_profile(),
                older_same_store,
                input.lexer_config(),
            ));
            next
        },
        {
            let mut next = baseline.clone();
            next.resolved_input = Some(tcl_model::input::ResolvedAnalysisInput::new(
                input.analyser_profile(),
                input.unit_profile(),
                older,
                input.lexer_config(),
            ));
            next
        },
    ]
    .into_boxed_slice()
    {
        assert!(
            unavailable
                .original_object_configurations()
                .next()
                .is_some()
        );
        let mask = external_mask_at(source, &unavailable, "visible");
        assert_eq!(mask, ExternalObjectDispatchMask::Unavailable);
        assert!(mask.withholds_workspace_fallback());
    }
    let changed = source.replace("return VISIBLE", "return CHANGED");
    let mask = external_mask_at(&changed, &baseline, "visible");
    assert_eq!(mask, ExternalObjectDispatchMask::Unavailable);
    assert!(mask.withholds_workspace_fallback());
}

#[test]
fn definition_bare_self_bracket_dispatch_resolves_like_my() {
    crate::install_surfaces();
    assert_self_bracket_dispatch_resolves_like_my("[self]");
}

#[test]
fn definition_self_object_bracket_dispatch_resolves_like_my() {
    crate::install_surfaces();
    assert_self_bracket_dispatch_resolves_like_my("[self object]");
}

/// tclsh 8.6, 9.0, 9.1: a method body runs in its object's namespace with
/// `namespace path ::oo::Helpers`. A method declared inside
/// `namespace eval ::app` calls `::helper` (`ns_method.tcl`: `global`),
/// and `::oo::Helpers::helper`, even when defined after the class,
/// shadows `::helper` (`helpers_shadow.tcl`: `helpers`).
#[test]
fn definition_in_a_method_body_follows_the_object_namespace_lookup() {
    crate::install_surfaces();
    let ns = "proc helper {} {return global}\nnamespace eval ::app {\n    proc helper {} {return app}\n    oo::class create C {\n        method use {} { helper }\n    }\n}\n";
    assert_eq!(
        method_body_definition_lines(ns, "helper", 2),
        [[0], [0], [0]]
    );
    let helpers = "proc helper {} {return global}\noo::class create C {\n    method use {} { helper }\n}\nproc ::oo::Helpers::helper {} {return helpers}\n";
    assert_eq!(
        method_body_definition_lines(helpers, "helper", 1),
        [[4], [4], [4]]
    );
    // `self` only reads the call context and `my` dispatches to a method
    // whose own body is inspected, so neither leaves the lookup unproved.
    let introspecting = "proc helper {} {return global}\noo::class create C {\n    method other {} {}\n    method use {} { my other; set me [self]; helper }\n}\n";
    assert_eq!(
        method_body_definition_lines(introspecting, "helper", 1),
        [[0], [0], [0]]
    );
}

/// `my` lives in the object namespace (tclsh 8.6, 9.0, 9.1: `namespace
/// which my` is `::oo::Obj12::my`; `d_my.tcl` prints `method-q` despite a
/// global `proc my`), so it never names the global procedure; nor does
/// `self`, which `::oo::Helpers` holds (`self_shadow.tcl`: `1`). A method
/// that defines `helper` relative to the object namespace shadows the
/// global one for later calls (`relproc_shadow.tcl`: `global local`), so a
/// document with such a body leaves member-body heads unresolved.
#[test]
fn definition_in_a_method_body_demurs_on_object_namespace_commands() {
    crate::install_surfaces();
    let my = "proc my {args} {return global-my}\noo::class create C {\n    method m {} {return [my q]}\n    method q {} {return method-q}\n}\n";
    assert_eq!(
        method_body_definition_lines(my, "my", 1),
        [[], [], []] as [[u32; 0]; 3]
    );
    let own_self = "proc self {args} {return global-self}\noo::class create C {\n    method use {} { self }\n}\n";
    assert_eq!(
        method_body_definition_lines(own_self, "self", 1),
        [[], [], []] as [[u32; 0]; 3]
    );
    // tclsh 9.0, 9.1 (`link_shadow.tcl`: `global method`): `link` makes a
    // method callable as a command in the object namespace, so the call
    // never names the global procedure; the linked method answers.
    let linked = "proc helper {} {return global}\noo::class create C {\n    method helper {} {return method}\n    method mk {} { link helper }\n    method use {} { helper }\n}\n";
    assert_eq!(
        method_body_definition_lines(linked, "helper", 3)[1..],
        [[2], [2]]
    );
    let relproc = "proc helper {} {return global}\noo::class create C {\n    method mk {} { proc helper {} {return local} }\n    method use {} { helper }\n}\n";
    assert_eq!(
        method_body_definition_lines(relproc, "helper", 2),
        [[], [], []] as [[u32; 0]; 3]
    );
}
