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

use std::sync::Arc;
use tcl_diagnostics::analyser::{Analyser, AnalysisResult};
use tcl_ide_names::itcl_class_procs::itcl_class_proc_target_at;
use tcl_lib_itcl::ITCL_GRAMMAR;
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::CommandRegistry;
use tcl_registry::definer::{DefinerFamily, DefinitionBodyGrammar};

const OTHER_FAMILY: DefinitionBodyGrammar = DefinitionBodyGrammar {
    family: DefinerFamily::Snit,
    profile: tcl_registry::definer::SNIT_PROFILE,
    ..ITCL_GRAMMAR
};

fn analyse(source: &str, grammar: Option<&'static DefinitionBodyGrammar>) -> AnalysisResult {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let mut registry = CommandRegistry::build_default();
    let mut spec = registry.get("itcl::class").unwrap().clone();
    spec.name = "source_class";
    spec.required_package = None;
    spec.definition_body = grammar;
    registry.insert(spec);
    let context = tcl_registry::model::ingress::context_for_profile(profile)
        .with_command_store(Arc::new(registry));
    let input = ResolvedAnalysisInput::new(
        profile,
        profile,
        Arc::new(context),
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    Analyser::new()
        .with_resolved_input(input)
        .analyse(source, profile.name)
}

#[test]
fn contextual_itcl_targets_use_the_actual_store_instead_of_a_display_profile() {
    crate::install_surfaces();
    // naming.core.original-dispatch-region-context
    // docs/design/analysis/name-resolution-proofs/core-original-dispatch-region-context.md
    // Authored Logical definition grammar; no Native Itcl loader or class issuer.
    let source = "source_class C {proc make {} {return OK}}\nC::make\n";
    let analysis = analyse(source, Some(&ITCL_GRAMMAR));
    assert!(analysis.allows_lexical_declaration_advice());
    let expected = Some(("::C".to_owned(), "make".to_owned()));
    for nominal in ["tcl8.4", "tcl9.1"] {
        assert_eq!(
            itcl_class_proc_target_at(
                source,
                tcl_dialect::DialectProfile::find(nominal).unwrap(),
                1,
                4,
                &analysis
            ),
            expected
        );
    }
    assert!(
        itcl_class_proc_target_at(
            &format!("{source}# changed"),
            tcl_dialect::DialectProfile::plain_tcl(),
            1,
            4,
            &analysis
        )
        .is_none()
    );
}

#[test]
fn same_profile_family_metadata_keeps_known_non_itcl_and_missing_grammar_distinct() {
    crate::install_surfaces();
    // naming.core.original-dispatch-region-context
    // docs/design/analysis/name-resolution-proofs/core-original-dispatch-region-context.md
    let source = "source_class C {proc make {} {return OK}}\nC::make\nC make\n";
    let itcl = analyse(source, Some(&ITCL_GRAMMAR));
    let other = analyse(source, Some(&OTHER_FAMILY));
    let missing = analyse(source, None);
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    assert!(itcl_class_proc_target_at(source, profile, 1, 4, &itcl).is_some());
    assert!(itcl_class_proc_target_at(source, profile, 1, 4, &other).is_none());
    assert!(itcl_class_proc_target_at(source, profile, 1, 4, &missing).is_none());
}

#[test]
fn contextual_itcl_family_refuses_missing_or_foreign_retained_input() {
    crate::install_surfaces();
    // naming.core.original-dispatch-region-context
    // docs/design/analysis/name-resolution-proofs/core-original-dispatch-region-context.md
    let source = "source_class C {proc make {} {return OK}}\nC::make\n";
    let original = analyse(source, Some(&ITCL_GRAMMAR));
    let mut changed = original.clone();
    changed.resolved_input = None;
    assert!(
        itcl_class_proc_target_at(
            source,
            tcl_dialect::DialectProfile::plain_tcl(),
            1,
            4,
            &changed
        )
        .is_none()
    );
    let other = analyse(source, Some(&OTHER_FAMILY));
    changed.resolved_input = other.resolved_input.clone();
    assert!(
        itcl_class_proc_target_at(
            source,
            tcl_dialect::DialectProfile::plain_tcl(),
            1,
            4,
            &changed
        )
        .is_none()
    );
    changed = original;
    changed.dialect = "a reporting label".to_owned();
    assert!(
        itcl_class_proc_target_at(
            source,
            tcl_dialect::DialectProfile::plain_tcl(),
            1,
            4,
            &changed
        )
        .is_some()
    );
}

#[test]
fn actual_itcl_reference_calls_keep_source_currency_and_the_selected_family() {
    crate::install_surfaces();
    // naming.core.original-dispatch-region-context
    // docs/design/analysis/name-resolution-proofs/core-original-dispatch-region-context.md
    let source = "source_class C {proc make {} {return OK}}\nC::make\nC make\n";
    let itcl = analyse(source, Some(&ITCL_GRAMMAR));
    let sites = tcl_ide_nav::references::obj_method_call_sites(
        source,
        tcl_dialect::DialectProfile::find("tcl9.1").unwrap(),
        &itcl,
        "::C",
        "make",
        true,
        &[],
    );
    assert_eq!(sites.len(), 1);
    assert_eq!(
        &source[sites[0].start() as usize..sites[0].end() as usize],
        "make"
    );
    assert_eq!(
        sites[0].start() as usize,
        source.find("C::make").unwrap() + 3
    );
    let changed = format!("{source}# changed");
    assert_eq!(
        tcl_ide_nav::references::obj_method_call_sites(
            &changed,
            tcl_dialect::DialectProfile::plain_tcl(),
            &itcl,
            "::C",
            "make",
            true,
            &[]
        ),
        [] as [tcl_lexer::Span; 0]
    );
    let mut missing = itcl.clone();
    missing.resolved_input = None;
    assert_eq!(
        tcl_ide_nav::references::obj_method_call_sites(
            source,
            tcl_dialect::DialectProfile::plain_tcl(),
            &missing,
            "::C",
            "make",
            true,
            &[]
        ),
        [] as [tcl_lexer::Span; 0]
    );
    let other = analyse(source, Some(&OTHER_FAMILY));
    assert!(
        tcl_ide_nav::references::obj_method_call_sites(
            source,
            tcl_dialect::DialectProfile::plain_tcl(),
            &other,
            "::C",
            "make",
            true,
            &[]
        )
        .iter()
        .all(|span| span.start() as usize != source.find("C::make").unwrap() + 3)
    );
}

#[test]
fn family_identity_does_not_change_qualified_member_dispatch() {
    const RENAMED_FAMILY: DefinitionBodyGrammar = DefinitionBodyGrammar {
        family: DefinerFamily::Snit,
        ..ITCL_GRAMMAR
    };
    crate::install_surfaces();
    let source = "source_class C {proc make {} {return OK}}\nC::make\n";
    let analysis = analyse(source, Some(&RENAMED_FAMILY));
    assert_eq!(
        itcl_class_proc_target_at(
            source,
            tcl_dialect::DialectProfile::plain_tcl(),
            1,
            4,
            &analysis
        ),
        Some(("::C".to_owned(), "make".to_owned()))
    );
}
