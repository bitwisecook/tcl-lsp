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

//! Procedure inlining shape and source-ownership controls.
//!
//! These are IR-shape tests: they verify the structure the splice leaves. What
//! the spliced code answers is run, against what the definitions answer as
//! procedures, by `tcl-spectcl`'s `codegen_stamps.rs` (a pack's bodies, through
//! the compile service) and `tcl-vm`'s `command_mutation_deopt_e2e.rs` (a module's
//! own procedures).

use super::*;
use std::collections::HashSet;
pub(super) fn logical_module_for(
    source: &str,
) -> (std::sync::Arc<tcl_registry::model::ContextRegistry>, Module) {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let context = tcl_registry::model::ingress::context_for_profile(profile);
    let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::clone(&context),
        LexerConfig::for_file_grammar(profile.grammar),
    );
    assert!(input.has_logical_source_name_context());
    assert!(
        tcl_native_model::InvocationDialect::of_profile(profile)
            .authored_name_policy()
            .is_some()
    );
    let entry = tcl_compiler::command_binding::SourceAnalysisEntry::for_logical_source(&input)
        .expect("actual explicit Logical source input");
    let module = tcl_compiler::compilation_unit::CompilationUnit::build_with_source_entry(
        source,
        tcl_compiler::compilation_unit::UnitBuildOptions {
            registry: context.commands(),
            defer_top_level: false,
            config: input.lexer_config(),
            dialect: Some(profile),
            external_call_sites: None,
            declared_commands: None,
        },
        &entry,
    )
    .ir_module;
    (context, module)
}

// the value of a call, and where it goes

// what a body reads

// the words a body keeps as text

#[test]
fn original_list_argument_projection_uses_selected_whole_word_syntax() {
    // naming.inlining.original-frame-source-context
    // docs/design/analysis/name-resolution-proofs/inlining-original-frame-source-context.md
    // Generated source-word advice, independently of any list worker or frame.
    for dialect in ["tcl8.4", "tcl8.6", "tcl9.0", "jim"] {
        let config = LexerConfig::from_grammar(tcl_dialect::grammar_of_dialect_name(Some(dialect)));
        for source in [
            "plain",
            "$x",
            "${literal$dollar}",
            "$arr($idx)",
            "[list a b]",
            r"escaped\ space",
            r"escaped\{brace",
            "café",
            "foo{bar}",
        ] {
            assert!(list_clean_for_splice(source, config), "{dialect}: {source}");
        }
        for source in [
            "",
            "two words",
            "one; two",
            "{literal}",
            "\"literal\"",
            "[unfinished",
            "${unfinished",
        ] {
            assert!(
                !list_clean_for_splice(source, config),
                "{dialect}: {source}"
            );
        }
    }
    let c8 = LexerConfig::from_grammar(tcl_dialect::grammar_of_dialect_name(Some("tcl8.6")));
    let c9 = LexerConfig::from_grammar(tcl_dialect::grammar_of_dialect_name(Some("tcl9.0")));
    assert!(list_clean_for_splice("${a{b}c}", c8));
    assert!(list_clean_for_splice("${a{b}c}", c9));
    let mut names = HashSet::new();
    record_local_base("scalar(open", &mut names);
    record_local_base("scalar(closed)tail", &mut names);
    record_local_base("arr(index)", &mut names);
    assert_eq!(
        names,
        HashSet::from([
            "scalar(open".to_owned(),
            "scalar(closed)tail".to_owned(),
            "arr".to_owned()
        ])
    );
}

#[test]
fn a_live_splice_numbers_itself_past_every_prefix_its_source_spells() {
    assert_eq!(first_unspelled_splice(b"proc caller {n} {vdouble $n}"), 1);
    assert_eq!(
        first_unspelled_splice(b"set __inline_0__x 5; set __inline_7__y 6; set __inline_z 1"),
        8
    );
    assert_eq!(first_unspelled_splice(b"__inline_"), 1);
}
