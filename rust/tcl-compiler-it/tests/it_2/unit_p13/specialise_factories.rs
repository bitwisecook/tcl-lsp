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

//! Moved from `tcl-compiler/src/specialise_factories.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::ir::Module;
use tcl_compiler::command_binding::ir_facts::ModuleBinding;
use tcl_compiler::interprocedural::test_body_identity::fixture_id_if_present;
use tcl_compiler::lowering::lower_to_ir;
use tcl_compiler::specialise_factories::*;
use tcl_registry::CommandRegistry;

fn registry() -> CommandRegistry {
    CommandRegistry::build_default()
}

fn factory(source: &str) -> Module {
    lower_to_ir(source, registry().facts())
}

fn installed(module: &Module) -> Vec<&tcl_compiler::command_binding::ir::Procedure> {
    module
        .installed_procedure_body_units
        .keys()
        .map(|key| &module.body_units[key])
        .collect()
}

#[test]
fn cap_limits_metadata_and_preserves_calls() {
    crate::install_surfaces();
    let mut module = factory(
        "proc F {name value} {proc $name {} [subst -nocommands {return $value}]}\nF a 1\nF b 2",
    );
    assert_eq!(installed(&module).len(), 2);
    let before = module.top_level.clone();
    specialise_factories_with_cap(&mut module, registry().facts(), 1);
    assert_eq!(installed(&module).len(), 1);
    assert_eq!(module.top_level, before);
    assert!(fixture_id_if_present(&module.procedures, "::a").is_none());
    assert!(fixture_id_if_present(&module.procedures, "::b").is_none());
}

#[test]
fn installed_factory_body_is_analysis_only_and_call_is_retained() {
    crate::install_surfaces();
    let mut module = factory(
        "proc F {name value} {proc $name {x} [subst -nocommands {return $value}]}\nF made 7",
    );
    let before = module.top_level.clone();
    specialise_factories(&mut module, registry().facts());
    let units = installed(&module);
    assert_eq!(
        units.len(),
        1,
        "{:#?}",
        module.installed_procedure_body_units
    );
    assert_eq!(units[0].name, "::made");
    assert_eq!(units[0].body_source.as_deref(), Some("return 7"));
    assert_eq!(units[0].params, ["x"]);
    assert!(fixture_id_if_present(&module.procedures, "::made").is_none());
    assert_eq!(module.top_level, before);
    assert!(
        module
            .executable_script_roots()
            .iter()
            .all(|(body, _)| *body != &units[0].body)
    );
}

#[test]
fn jim_definition_result_and_native_call_are_preserved() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("jim").commands();
    let mut module = lower_to_ir(
        "proc F {name value} {proc $name {} [subst -nocommands {return $value}]}\nset result [F made 7]",
        registry.facts(),
    );
    let before = module.top_level.clone();
    specialise_factories(&mut module, registry.facts());
    assert_eq!(installed(&module).len(), 1);
    assert_eq!(module.top_level, before);
    assert!(fixture_id_if_present(&module.procedures, "::made").is_none());
    assert_eq!(
        module.parameter_grammar(),
        Some(tcl_dialect::ParameterGrammar::Jim)
    );
}

#[test]
fn metadata_requires_reached_normal_installation() {
    crate::install_surfaces();
    for source in [
        "proc F {name value} {proc $name {} [subst -nocommands {return $value}]}",
        "proc F {name value} {proc $name {} [subst -nocommands {return $value}]}\nF $unknown 7",
        "proc F {name value} {proc $name {} [subst -nocommands {return $value}]}\nrename subst oldsubst\nproc subst args {error BOOM}\ncatch {F made 7}",
        "proc F {name value} {proc $name {} [subst -nocommands {return $value}]}\nF made 7\nrename made {}",
    ] {
        let module = factory(source);
        assert!(installed(&module).is_empty(), "{source}");
    }
}

#[test]
fn metadata_uses_actual_definition_namespace_not_caller_namespace() {
    crate::install_surfaces();
    let module = factory(
        "proc F {name value} {proc $name {} [subst -nocommands {return $value}]}\nnamespace eval n {F made 7}",
    );
    let units = installed(&module);
    assert_eq!(units.len(), 1);
    assert_eq!(units[0].name, "::made");
    assert!(units[0].qualified_name.starts_with("::installed-body#"));
}
