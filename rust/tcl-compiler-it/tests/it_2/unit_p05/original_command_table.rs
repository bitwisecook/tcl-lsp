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
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
use tcl_compiler::command_binding::*;

#[test]
fn original_initial_table_selects_the_registered_handler() {
    crate::install_surfaces();
    for version in tcl_dialect::TclVersion::ALL {
        let dialect = tcl_native_model::InvocationDialect::for_version(version);
        let registry =
            tcl_registry::model::ingress::static_context_for(version.dialect_profile_name())
                .commands();
        let config = tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar);
        let bindings = SourceCommandBindings::analyse_with_options(
            "proc p {} {}",
            config,
            registry.facts(),
            tcl_compiler::command_binding::SourceAnalysisOptions {
                invocation_dialect: Some(dialect),
                ..Default::default()
            },
        );
        let selected = bindings.invocation_at_source("proc", 0);
        assert!(!selected.unknown && !selected.may_be_absent, "{version:?}");
        let [target] = selected.targets.as_slice() else {
            panic!("one actual modeled Registry handler");
        };
        assert!(target.registry_backed);
        assert_eq!(
            registry.get(&target.command).unwrap().lowering_hook,
            Some(tcl_registry::hooks::LoweringHookId::Proc)
        );
    }
}
