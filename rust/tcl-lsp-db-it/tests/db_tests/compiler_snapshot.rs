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

use tcl_compiler::command_binding::ir_facts::CommandTokensBinding;
use tcl_compiler::compilation_unit::{CompilationUnit, UnitBuildOptions};

#[test]
fn same_name_bodies_keep_the_selected_execution_profile() {
    use tcl_dialect::model::{DialectPoint, Release};
    crate::common::install_surfaces();
    for release in [Release::JIM_0_80, Release::JIM_0_84] {
        let point = DialectPoint::canonical(release);
        let profile =
            tcl_dialect::DialectProfile::projected_from_point("jim", &[], "Jim", point).intern();
        let registry = tcl_registry::CommandRegistry::build_default().project_for_profile(profile);
        let unit = CompilationUnit::build_with_options(
            "return DONE",
            UnitBuildOptions {
                registry: registry.facts(),
                defer_top_level: false,
                config: tcl_lexer::LexerConfig::from_grammar(profile.grammar),
                dialect: Some(profile),
                external_call_sites: None,
                declared_commands: None,
            },
        );
        assert_eq!(
            unit.ir_module.dialect_profile.unwrap().core_point,
            Some(point)
        );
        let dialect = unit
            .ir_module
            .top_level
            .statements
            .iter()
            .filter_map(|statement| statement.tokens())
            .filter_map(|tokens| tokens.source_binding())
            .find_map(|binding| binding.variable_context.invocation_dialect)
            .expect("the selected profile reaches source lowering");
        assert_eq!(dialect.core_point, Some(point));
    }
}
