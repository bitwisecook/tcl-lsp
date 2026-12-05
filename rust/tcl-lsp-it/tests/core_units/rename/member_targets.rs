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

use super::*;

// Source test: rename::tests::member_targets::method_target_abstains_on_a_parameter_sharing_a_method_name
#[test]
fn rename_042_method_target_abstains_on_a_parameter_sharing_a_method_name() {
    crate::install_surfaces();
    let src = "oo::class create Widget {\n    method foo {x} { return $x }\n    method bar {foo} { return $foo }\n}\n";
    let analysis = analyse(src);
    assert_eq!(
        method_target_with_access(src, 2, 16, &analysis),
        None,
        "a parameter word must not resolve to the same-named method"
    );
}

// Source test: rename::tests::member_targets::method_target_abstains_on_an_unlinked_bareword_sibling_call
#[test]
fn rename_043_method_target_abstains_on_an_unlinked_bareword_sibling_call() {
    crate::install_surfaces();
    let src = "oo::class create Widget {\n    method foo {x} { return $x }\n    method bar {} { return [foo 42] }\n}\n";
    let analysis = analyse(src);
    assert_eq!(
        method_target_with_access(src, 2, 28, &analysis),
        None,
        "an un-linked bareword sibling call is not a reference to the method"
    );
}

// Source test: rename::tests::member_targets::method_target_classifies_a_bare_class_receiver_as_a_classmethod
#[test]
fn rename_044_method_target_classifies_a_bare_class_receiver_as_a_classmethod() {
    crate::install_surfaces();
    let src =
        "oo::class create Widget {\n    self { method make {} { return 1 } }\n}\nWidget make\n";
    let analysis = Analyser::new().analyse(src, "tcl9.0").clone();
    assert_eq!(
        method_target_with_access(src, 3, 8, &analysis),
        Some((
            "::Widget".to_owned(),
            "make".to_owned(),
            true,
            tcl_ide_workspace::workspace_index::MethodAccess::External
        )),
    );
}

// Source test: rename::tests::member_targets::method_target_does_not_inherit_a_parents_self_method
#[test]
fn rename_045_method_target_does_not_inherit_a_parents_self_method() {
    crate::install_surfaces();
    let src = concat!(
        "oo::class create Widget {\n",
        "    self { method make {} { return 1 } }\n",
        "}\n",
        "oo::class create Gadget {\n",
        "    superclass Widget\n",
        "}\n",
        "Gadget make\n",
    );
    let analysis = Analyser::new().analyse(src, "tcl9.0").clone();
    let target = method_target_with_access(src, 6, 8, &analysis);
    assert!(
        target.is_none_or(|(_, _, is_classmethod, _)| !is_classmethod),
        "an inherited `self method` is not the subclass's classmethod",
    );
}

// Source test: rename::tests::member_targets::method_target_falls_through_when_the_class_side_lacks_the_member
#[test]
fn rename_046_method_target_falls_through_when_the_class_side_lacks_the_member() {
    crate::install_surfaces();
    let src = "oo::class create Widget {\n    method make {} { return 1 }\n}\nWidget make\n";
    let analysis = analyse(src);
    assert_eq!(
        method_target_with_access(src, 3, 8, &analysis),
        Some((
            "::Widget".to_owned(),
            "make".to_owned(),
            false,
            tcl_ide_workspace::workspace_index::MethodAccess::External
        )),
    );
}

// Source test: rename::tests::member_targets::method_target_fires_on_a_linked_bareword_call
#[test]
fn rename_047_method_target_fires_on_a_linked_bareword_call() {
    crate::install_surfaces();
    let src = "oo::class create Widget {\n    constructor {} { link foo }\n    method foo {x} { return $x }\n    method bar {} { return [foo 42] }\n}\n";
    let analysis = Analyser::new().analyse(src, "tcl9.0").clone();
    let target = method_target_with_access(src, 3, 28, &analysis);
    assert_eq!(
        target,
        Some((
            "::Widget".to_owned(),
            "foo".to_owned(),
            false,
            tcl_ide_workspace::workspace_index::MethodAccess::Internal
        )),
        "a linked bareword sibling call must resolve to the member"
    );
}

// Source test: rename::tests::member_targets::method_target_fires_on_the_members_own_declaration_name
#[test]
fn rename_048_method_target_fires_on_the_members_own_declaration_name() {
    crate::install_surfaces();
    let src = "oo::class create Widget {\n    method foo {x} { return $x }\n    method bar {} { return [foo 42] }\n}\n";
    let analysis = analyse(src);
    let target = method_target_with_access(src, 1, 11, &analysis);
    assert_eq!(
        target,
        Some((
            "::Widget".to_owned(),
            "foo".to_owned(),
            false,
            tcl_ide_workspace::workspace_index::MethodAccess::Internal
        )),
        "cursor on the `foo` declaration must resolve to Widget's `foo`"
    );
}

// Source test: rename::tests::member_targets::method_target_keeps_an_object_handle_receiver_instance_side
#[test]
fn rename_049_method_target_keeps_an_object_handle_receiver_instance_side() {
    crate::install_surfaces();
    let src = "oo::class create Widget {\n    method make {} { return 1 }\n}\nset w [Widget new]\n$w make\n";
    let analysis = analyse(src);
    assert_eq!(
        method_target_with_access(src, 4, 4, &analysis),
        Some((
            "::Widget".to_owned(),
            "make".to_owned(),
            false,
            tcl_ide_workspace::workspace_index::MethodAccess::External
        )),
    );
}

// Source test: rename::tests::member_targets::untargeted_member_target_answers_only_inside_the_class_body
#[test]
fn rename_050_untargeted_member_target_answers_only_inside_the_class_body() {
    crate::install_surfaces();
    let analysis = analyse(IDX79_HAZARD);
    let at = |line: u32, ch: u32| lsp_offset(IDX79_HAZARD, line, ch);
    assert_eq!(
        untargeted_member_rename_target(&analysis, "X", at(8, 11)),
        Some(("::Vector3d".to_owned(), "X".to_owned(), false)),
        "the export bareword names the member"
    );
    assert_eq!(
        untargeted_member_rename_target(&analysis, "X", at(4, 23)),
        Some(("::Vector3d".to_owned(), "X".to_owned(), false)),
        "the untracked call site's method word names the member"
    );
    assert_eq!(
        untargeted_member_rename_target(&analysis, "other", at(4, 18)),
        None,
        "a word that names no member of the enclosing class must abstain"
    );
    assert_eq!(
        untargeted_member_rename_target(&analysis, "X", 0),
        None,
        "outside any class body there is no member to resolve"
    );
}

// Source test: rename::tests::member_targets::workspace_callback_dispatch_obeys_mixin_mro_over_child_override
#[test]
fn rename_051_workspace_callback_dispatch_obeys_mixin_mro_over_child_override() {
    use tcl_ide_workspace::workspace_index::{MethodAccess, WorkspaceIndex};
    crate::install_surfaces();

    let base = analyse("oo::class create Base { method read {} {} }\n");
    let mixin = analyse("oo::class create Mixin { method read {} {} }\n");
    let child_src = "oo::class create Child {\n    superclass Base\n    mixin Mixin\n    method read {} {}\n    method wire {chan} { fileevent $chan readable [namespace code [list my read]] }\n}\n";
    let child = analyse(child_src);
    let index = WorkspaceIndex::from_documents([
        ("file:///base.tcl", &base),
        ("file:///mixin.tcl", &mixin),
        ("file:///child.tcl", &child),
    ]);
    assert_eq!(
        method_target_with_access_in_workspace(
            child_src,
            4,
            75,
            &child,
            Some((&index, "file:///child.tcl")),
        ),
        Some((
            "::Child".to_owned(),
            "read".to_owned(),
            false,
            MethodAccess::Internal,
        )),
    );
    // The MRO fact this test exists for, pinned where it is decided: a
    // `mixin` is searched ahead of the class's own table, so the chain
    // rooted at the receiver enters `Mixin::read`, not `Child`'s override.
    assert_eq!(
        index
            .method_dispatch_chain("::Child", "read", MethodAccess::Internal)
            .first()
            .map(|c| c.uri.as_str()),
        Some("file:///mixin.tcl"),
    );
}

// Source test: rename::tests::member_targets::workspace_rejects_inherited_namespace_wrapped_external_private_callback
#[test]
fn rename_052_workspace_rejects_inherited_namespace_wrapped_external_private_callback() {
    use tcl_ide_workspace::workspace_index::WorkspaceIndex;
    crate::install_surfaces();

    let base_src = "oo::class create Base {\n    method read {} {}\n    unexport read\n}\n";
    let child_src = "oo::class create Child {\n    superclass Base\n    method wire {chan} {\n        fileevent $chan readable [namespace code [list [self] read]]\n    }\n}\n";
    let base = analyse(base_src);
    let child = analyse(child_src);
    let index = WorkspaceIndex::from_documents([
        ("file:///base.tcl", &base),
        ("file:///child.tcl", &child),
    ]);
    assert!(
        method_target_with_access_in_workspace(
            child_src,
            3,
            64,
            &child,
            Some((&index, "file:///child.tcl")),
        )
        .is_none()
    );
}

// Source test: rename::tests::member_targets::workspace_resolves_inherited_namespace_wrapped_callback_with_internal_access
#[test]
fn rename_053_workspace_resolves_inherited_namespace_wrapped_callback_with_internal_access() {
    use tcl_ide_workspace::workspace_index::{MethodAccess, WorkspaceIndex};
    crate::install_surfaces();

    let base_src = "oo::class create Base {\n    method read {} {}\n    unexport read\n}\n";
    let child_src = "oo::class create Child {\n    superclass Base\n    method wire {chan} {\n        fileevent $chan readable [namespace code [list my read]]\n    }\n}\n";
    let base = analyse(base_src);
    let child = analyse(child_src);
    let index = WorkspaceIndex::from_documents([
        ("file:///base.tcl", &base),
        ("file:///child.tcl", &child),
    ]);
    // The resolved target is the **receiver**, exactly as a bare `$obj
    // method` position resolves to one: the provider is whatever the
    // workspace chain rooted there reaches, and re-rooting the chain at
    // the provider instead would drop the receiver's own `export` /
    // `unexport` stub on the way.
    assert_eq!(
        method_target_with_access_in_workspace(
            child_src,
            3,
            60,
            &child,
            Some((&index, "file:///child.tcl")),
        ),
        Some((
            "::Child".to_owned(),
            "read".to_owned(),
            false,
            MethodAccess::Internal,
        )),
    );
    // …and that chain still names `Base` as the provider, so the
    // definition / lens / rename tiers reach the inherited declaration.
    assert_eq!(
        index
            .method_dispatch_chain("::Child", "read", MethodAccess::Internal)
            .first()
            .map(|c| c.uri.as_str()),
        Some("file:///base.tcl"),
    );
}
