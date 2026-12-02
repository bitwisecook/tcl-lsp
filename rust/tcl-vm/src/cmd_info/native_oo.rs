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

//! Actual `TclOO` private info ensemble registrations and original operands.

use crate::interp::Vm;
use crate::value::Value;
use tcl_native_model::native_tcloo_info::InfoOoEnsembleKind;
use tcl_registry::info_oo_subcommands;
use tcl_runtime_api::Completion;

pub(super) fn register(vm: &mut Vm) {
    let dialect = vm.actual_native_invocation_dialect();
    let Some(version) = dialect.tcl_version else {
        return;
    };
    for (member, identity, kind, workers) in [
        (
            "class",
            "oo::InfoClass",
            InfoOoEnsembleKind::Class,
            CLASS_WORKERS,
        ),
        (
            "object",
            "oo::InfoObject",
            InfoOoEnsembleKind::Object,
            OBJECT_WORKERS,
        ),
    ] {
        let Some(namespace) = dialect.info_oo_ensemble_namespace(member) else {
            continue;
        };
        if vm.command_kind(namespace).is_some()
            && vm.stock_native_identity(namespace).as_deref() != Some(identity)
        {
            continue;
        }
        let admitted = info_oo_subcommands(kind, version);
        vm.register_stock_namespace_ensemble(identity, namespace, workers, admitted.names());
    }
}

macro_rules! workers {
    ($table:ident, $handler:path, $($function:ident => $member:literal),+ $(,)?) => {
        const $table: &[(&str, crate::command::BuiltinFn)] = &[
            $(($member, $function)),+
        ];
        $(fn $function(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
            let mut invocation = Vec::with_capacity(args.len() + 1);
            invocation.push(Value::string($member));
            invocation.extend_from_slice(args);
            $handler(vm, &invocation)
        })+
    };
}

workers! {
    CLASS_WORKERS, crate::cmd_oo::info_class,
    class_call => "call",
    class_constructor => "constructor",
    class_definition => "definition",
    class_definitionnamespace => "definitionnamespace",
    class_destructor => "destructor",
    class_filters => "filters",
    class_forward => "forward",
    class_instances => "instances",
    class_methods => "methods",
    class_methodtype => "methodtype",
    class_mixins => "mixins",
    class_properties => "properties",
    class_subclasses => "subclasses",
    class_superclasses => "superclasses",
    class_variables => "variables",
}

workers! {
    OBJECT_WORKERS, crate::cmd_oo::info_object,
    object_call => "call",
    object_class => "class",
    object_creationid => "creationid",
    object_definition => "definition",
    object_filters => "filters",
    object_forward => "forward",
    object_isa => "isa",
    object_methods => "methods",
    object_methodtype => "methodtype",
    object_mixins => "mixins",
    object_namespace => "namespace",
    object_properties => "properties",
    object_variables => "variables",
    object_vars => "vars",
}
