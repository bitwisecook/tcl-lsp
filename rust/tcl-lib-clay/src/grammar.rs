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

//! Source inventory for Tcllib 2.0 Clay's definition vocabulary.

use tcl_registry::definer::{
    DefinerFamily, DefinitionBodyGrammar, INSTANCE_METHOD, METHOD_ROLES, MemberEffect,
    MemberRefKind, MemberSpec, MemberVisibility, RelationSlot, SlotOp,
    TCLOO_MEMBER_BODY_NAMESPACE_PATH, TCLOO_METHOD_VISIBILITY_ARGUMENT, relation,
};

const MEMBERS: &[MemberSpec] = &[
    // DefineThunk passes every original method argument to oo::define.
    MemberSpec::flat("method", METHOD_ROLES, INSTANCE_METHOD)
        .optional_argument(TCLOO_METHOD_VISIBILITY_ARGUMENT),
    // These operations may transform names, rewrite bodies, add methods or
    // change dispatch. They supply no unchanged method-body declaration.
    MemberSpec::flat("constructor", &[], MemberEffect::Configuration),
    MemberSpec::flat("destructor", &[], MemberEffect::Configuration),
    // `::clay::dialect::SuperClass` sets the named classes and appends the
    // dialect's root `::clay::object`, which stays implicit here as
    // `::oo::object` does for TclOO. A relative name is canonicalised against
    // the class's own namespace first, unlike `oo::define`.
    MemberSpec::all_refs(
        "superclass",
        MemberRefKind::Class,
        relation(RelationSlot::Superclass),
    )
    .slot_spec(SlotOp::Set, false),
    // `DefineThunk` hands these to `oo::define` unchanged.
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
    MemberSpec::flat("variable", &[], MemberEffect::Configuration),
    MemberSpec::flat("forward", &[], MemberEffect::Configuration),
    MemberSpec::flat("self", &[], MemberEffect::Configuration),
    MemberSpec::flat("clay", &[], MemberEffect::Configuration),
    MemberSpec::flat("aliases", &[], MemberEffect::Configuration),
    MemberSpec::flat("Array", &[], MemberEffect::Configuration),
    MemberSpec::flat("Dict", &[], MemberEffect::Configuration),
    MemberSpec::flat("Variable", &[], MemberEffect::Configuration),
    MemberSpec::flat("Delegate", &[], MemberEffect::Configuration),
    MemberSpec::flat("Option", &[], MemberEffect::Configuration),
    MemberSpec::flat("Option_Class", &[], MemberEffect::Configuration),
    MemberSpec::flat("Method", &[], MemberEffect::Configuration),
    MemberSpec::flat("Class_Method", &[], MemberEffect::Configuration),
    MemberSpec::flat("class_method", &[], MemberEffect::Configuration),
    MemberSpec::flat("Ensemble", &[], MemberEffect::Configuration),
];

/// Original class/member syntax. A lowercase `method` reaches `oo::define`
/// unchanged and names a `TclOO` method; package loading, class creation,
/// configuration, generated methods and actual receiver entry remain unknown.
pub static CLAY_GRAMMAR: DefinitionBodyGrammar = DefinitionBodyGrammar {
    family: DefinerFamily::Clay,
    profile: tcl_registry::definer::CLAY_PROFILE,
    members: MEMBERS,
    implicit_vars: &[],
    implicit_receiver_vars: &[],
    member_body_namespace_path: TCLOO_MEMBER_BODY_NAMESPACE_PATH,
    builtin_type_methods: &[],
    builtin_object_methods: &[],
    builtin_terminating_methods: &[],
    member_body_commands: &[],
    bare_word_construction: false,
    bare_word_construction_hint: None,
    bare_word_construction_source_hint: None,
    dynamic_method_dispatch: true,
    manufacturers: &[],
    unknown_dispatch_method: None,
    property_accessor_methods: &[],
};
