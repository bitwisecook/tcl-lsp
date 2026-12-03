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

//! Moved from `rust/tcl-compiler/src/lowering/source_body_syntax.rs`'s `tests` module (item 264a, package P08).

#![allow(unused_imports)]
pub(crate) use super::*;
pub(crate) use super::{CommandTokens, Lowerer, Script, SegmentedCommand, Statement};
pub(crate) use std::hash::{Hash, Hasher};

mod tests {

    use super::*;
    use std::cell::{Cell, RefCell};
    use std::sync::Arc;

    fn native_input() -> tcl_model::input::ResolvedAnalysisInput {
        let context =
            tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
        let profile = context.commands().profile().unwrap();
        tcl_model::input::ResolvedAnalysisInput::new(
            profile,
            profile,
            Arc::clone(&context),
            tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
        )
    }

    fn build(
        source: &str,
        input: &tcl_model::input::ResolvedAnalysisInput,
        cache: &SourceBodySyntaxCache<'_>,
    ) -> tcl_compiler::command_binding::ir::Module {
        // The cache serves unentered declarations, which need explicit unknown
        // history; no entry means a fresh interpreter that defines them.
        let entry =
            tcl_compiler::command_binding::SourceAnalysisEntry::unknown_history_for_test(input);
        let mut lowerer = Lowerer::with_config(
            input.borrowed_context_registry().commands().facts(),
            input.lexer_config(),
        )
        .with_resolved_analysis_input(input.clone())
        .with_source_body_syntax_cache(cache);
        lowerer.set_source_analysis_options(entry.options());
        tcl_compiler::lowering::lower_to_ir_with(lowerer, source)
    }

    /// Each of the three declarations keeps its own body unit: one generic
    /// `puts` call with no executed source or native admission.
    fn current_receipts(module: &tcl_compiler::command_binding::ir::Module) {
        assert_eq!(module.facts.original_native_declaration_body_units.len(), 3);
        for id in module.facts.original_native_declaration_body_units.keys() {
            assert!(module.procedure_ids.owns(*id));
            let procedure = module.body_units.get(id).unwrap();
            assert!(procedure.body.executed_source.is_none());
            assert!(procedure.body.facts.native_compilation_admission.is_none());
            let [
                Statement::Call {
                    command,
                    tokens: Some(tokens),
                    ..
                },
            ] = procedure.body.statements.as_slice()
            else {
                panic!("original literal body must remain one generic call")
            };
            assert_eq!(command, "puts");
            assert_eq!(tokens.words().len(), 2);
            assert!(
                tokens
                    .words()
                    .iter()
                    .all(|word| word.source().span.start() >= procedure.body_offset)
            );
        }
    }

    #[test]
    fn source_syntax_cache_reuses_only_unchanged_dependencies_and_restores_current_receipts() {
        crate::install_surfaces();
        let input = native_input();
        let cached =
            RefCell::new(Vec::<(SourceBodySyntaxRequest, SourceBodySyntaxTemplate)>::new());
        let misses = Cell::new(0usize);
        let cache = |request: &SourceBodySyntaxRequest| {
            if let Some((_, template)) = cached.borrow().iter().find(|(old, _)| old == request) {
                return template.clone();
            }
            misses.set(misses.get() + 1);
            let template = request.lower_neutral();
            cached
                .borrow_mut()
                .push((request.clone(), template.clone()));
            template
        };
        let source =
            "proc a {} { puts 11111 }\nproc b {} { puts 22222 }\nproc c {} { puts 33333 }\n";
        let cold = build(source, &input, &cache);
        assert_eq!(misses.replace(0), 3, "each genuine source body lowers once");
        current_receipts(&cold);
        let edited = source.replace("22222", "99999999");
        let changed = build(&edited, &input, &cache);
        assert_eq!(misses.replace(0), 1, "only changed original syntax lowers");
        current_receipts(&changed);
        let shifted = build(&format!("\n{edited}"), &input, &cache);
        assert_eq!(
            misses.replace(0),
            0,
            "source relocation changes receipts, not syntax"
        );
        current_receipts(&shifted);
    }

    #[test]
    fn source_syntax_cache_keeps_complete_input_and_registry_generation() {
        crate::install_surfaces();
        let input = native_input();
        let source =
            "proc a {} { puts 11111 }\nproc b {} { puts 22222 }\nproc c {} { puts 33333 }\n";
        let requests = RefCell::new(Vec::<SourceBodySyntaxRequest>::new());
        let cache = |request: &SourceBodySyntaxRequest| {
            requests.borrow_mut().push(request.clone());
            request.lower_neutral()
        };
        current_receipts(&build(source, &input, &cache));
        assert_eq!(requests.borrow().len(), 3);
        let original = requests.borrow().clone();
        requests.borrow_mut().clear();
        let context =
            tcl_registry::model::ingress::resolve_environment("tcl9.0").default_context_registry();
        let profile = context.commands().profile().unwrap();
        let changed = tcl_model::input::ResolvedAnalysisInput::new(
            profile,
            profile,
            Arc::clone(&context),
            tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
        );
        current_receipts(&build(source, &changed, &cache));
        assert_eq!(requests.borrow().len(), 3);
        for (before, after) in original.iter().zip(requests.borrow().iter()) {
            assert_ne!(before, after);
        }
    }

    #[test]
    fn authored_original_expansion_never_enters_the_source_syntax_cache() {
        crate::install_surfaces();
        let registry = tcl_registry::CommandRegistry::build_default();
        let requests = Cell::new(0);
        let cache = |request: &SourceBodySyntaxRequest| {
            requests.set(requests.get() + 1);
            request.lower_neutral()
        };
        for source in [
            "proc f {} {puts {*}{a b}}\n",
            "proc f {words} {puts {*}$words}\n",
        ] {
            let module = tcl_compiler::lowering::lower_to_ir_with(
                Lowerer::with_config(registry.facts(), tcl_lexer::LexerConfig::default())
                    .with_source_body_syntax_cache(&cache),
                source,
            );
            assert_eq!(
                module.facts.original_authored_declaration_body_units.len(),
                1
            );
            assert_eq!(
                requests.replace(0),
                0,
                "original expansion remains fresh: {source}"
            );
        }
    }

    #[test]
    fn source_syntax_cache_declines_substitution_expansion_and_structured_lowering() {
        crate::install_surfaces();
        let input = native_input();
        let requests = Cell::new(0);
        let cache = |request: &SourceBodySyntaxRequest| {
            requests.set(requests.get() + 1);
            request.lower_neutral()
        };
        for source in [
            "proc f {x} {puts $x}\n",
            "proc f {} {puts [set x]}\n",
            "proc f {} {puts {*}{a b}}\n",
            "proc f {} {set value TEXT; return $value}\n",
            "proc f {} {namespace export f}\n",
        ] {
            let module = build(source, &input, &cache);
            assert_eq!(
                module.facts.original_native_declaration_body_units.len(),
                1,
                "{source}"
            );
            assert_eq!(
                requests.replace(0),
                0,
                "unsupported syntax must lower fresh: {source}"
            );
        }
    }
}
