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

//! Definition descriptors for pure compiler unit tests.

use tcl_dialect::model::SpecSurface;
use tcl_registry::definer::{
    BODY0_ROLES, CONSTRUCTOR, CTOR_ROLES, DESTRUCTOR, DeclaredMemberVisibility, DefinerFamily,
    DefinitionBodyGrammar, FORWARD_ROLES, INSTANCE_METHOD, METHOD_ROLES, ManufacturerMethod,
    MemberEffect, MemberReceiver, MemberRefKind, MemberSpec, MemberVisibility, RelationSlot,
    SlotOp, StateScope, TCLOO_METHOD_VISIBILITY_ARGUMENT, TCLOO_PROFILE, TYPE_METHOD, WrapperShift,
    declaring, relation, state,
};

pub(crate) const CREATE: ManufacturerMethod = ManufacturerMethod {
    keyword: "create",
    visibility: MemberVisibility::Exported,
    names_instance_at: Some(1),
    definition_body_at: Some(2),
    constructor_args_from: 2,
};

pub(crate) static DEFINITION: DefinitionBodyGrammar = DefinitionBodyGrammar {
    family: DefinerFamily::TclOo,
    profile: TCLOO_PROFILE,
    members: &[
        MemberSpec::flat("method", METHOD_ROLES, INSTANCE_METHOD)
            .optional_argument(TCLOO_METHOD_VISIBILITY_ARGUMENT),
        MemberSpec::flat("classmethod", METHOD_ROLES, TYPE_METHOD)
            .with_surface(SpecSurface::TCL90_PLUS),
        MemberSpec::flat("constructor", CTOR_ROLES, CONSTRUCTOR),
        MemberSpec::flat("destructor", BODY0_ROLES, DESTRUCTOR),
        MemberSpec::wrapper_or_body("private", declaring(DeclaredMemberVisibility::Private))
            .with_surface(SpecSurface::TCL90_PLUS),
        MemberSpec::all_vars("variable", state(StateScope::PerInstance))
            .slot_spec(SlotOp::Append, true),
        MemberSpec::all_refs(
            "superclass",
            MemberRefKind::Class,
            relation(RelationSlot::Superclass),
        )
        .slot_spec(SlotOp::Set, false),
        MemberSpec::all_refs("mixin", MemberRefKind::Class, relation(RelationSlot::Mixin))
            .slot_spec(SlotOp::Set, false),
        MemberSpec::all_refs(
            "filter",
            MemberRefKind::Method,
            relation(RelationSlot::Filter),
        )
        .slot_spec(SlotOp::Append, false),
        MemberSpec::all_refs("export", MemberRefKind::Method, MemberEffect::Visibility)
            .visibility(MemberVisibility::Exported),
        MemberSpec::all_refs("unexport", MemberRefKind::Method, MemberEffect::Visibility)
            .visibility(MemberVisibility::Unexported),
        MemberSpec::flat(
            "forward",
            FORWARD_ROLES,
            MemberEffect::Forward {
                name_slot: 0,
                prefix_slot: 1,
            },
        ),
        MemberSpec::wrapper_or_body(
            "self",
            WrapperShift {
                receiver: Some(MemberReceiver::TypeObject),
                visibility: None,
            },
        ),
        MemberSpec::flag_keyed("property", MemberEffect::Configuration)
            .with_surface(SpecSurface::TCL90_PLUS),
    ],
    implicit_vars: &[],
    implicit_receiver_vars: &[],
    member_body_namespace_path: &[],
    builtin_type_methods: &[],
    builtin_object_methods: &[],
    builtin_terminating_methods: &["unknown"],
    member_body_commands: &[],
    bare_word_construction: false,
    bare_word_construction_hint: None,
    bare_word_construction_source_hint: None,
    dynamic_method_dispatch: false,
    manufacturers: &[CREATE],
    unknown_dispatch_method: Some("unknown"),
    property_accessor_methods: &[],
};
