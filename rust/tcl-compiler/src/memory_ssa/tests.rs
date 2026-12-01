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

#[test]
fn memory_location_display() {
    let local = MemoryLocation::new(MemoryLocationKind::Local, "x");
    assert_eq!(local.display(), "x");

    let upvar = MemoryLocation::with_qualifier(MemoryLocationKind::Upvar, "local_x", "caller_x");
    assert_eq!(upvar.display(), "upvar(caller_x -> local_x)");

    let global = MemoryLocation::new(MemoryLocationKind::Global, "g");
    assert_eq!(global.display(), "global(g)");

    let ns = MemoryLocation::with_qualifier(MemoryLocationKind::NamespaceVar, "var", "::foo");
    assert_eq!(ns.display(), "ns(::foo::var)");

    let ivar = MemoryLocation::with_qualifier(MemoryLocationKind::InstanceVar, "self_x", "MyClass");
    assert_eq!(ivar.display(), "ivar(MyClass::self_x)");

    let elem = MemoryLocation::with_qualifier(MemoryLocationKind::ArrayElement, "arr", "key");
    assert_eq!(elem.display(), "arr(key)");

    let unk = MemoryLocation::new(MemoryLocationKind::Unknown, "?");
    assert_eq!(unk.display(), "?(?)");
}

#[test]
fn alias_set_may_alias_and_names() {
    let mut locs = HashSet::new();
    locs.insert(MemoryLocation::new(MemoryLocationKind::Local, "a"));
    locs.insert(MemoryLocation::new(MemoryLocationKind::Local, "b"));
    let set = AliasSet::new(locs, "upvar");
    assert!(set.may_alias(&MemoryLocation::new(MemoryLocationKind::Local, "a")));
    assert!(!set.may_alias(&MemoryLocation::new(MemoryLocationKind::Local, "c")));
    assert!(set.contains_name("a"));
    assert!(set.contains_name("b"));
    assert!(!set.contains_name("c"));
    let names = set.names();
    assert!(names.contains("a"));
    assert!(names.contains("b"));
    assert_eq!(names.len(), 2);
}

#[test]
fn memory_op_constructors() {
    let loc = MemoryLocation::new(MemoryLocationKind::Local, "x");
    let def = MemoryOp::new_def(loc.clone(), 3, "b", 1);
    assert_eq!(def.kind, MemoryOpKind::Def);
    assert_eq!(def.version, 3);

    let uv = MemoryOp::new_use(loc.clone(), 3, "b", 2);
    assert_eq!(uv.kind, MemoryOpKind::Use);
    assert_eq!(uv.reaching_version, 3);
    assert_eq!(uv.version, 3);

    let phi = MemoryOp::new_phi(loc.clone(), 4, "join");
    assert_eq!(phi.kind, MemoryOpKind::Phi);
    assert_eq!(phi.statement_index, -1);

    let clob = MemoryOp::new_clobber(5, "b", 7);
    assert_eq!(clob.kind, MemoryOpKind::Clobber);
    assert_eq!(clob.location.kind, MemoryLocationKind::Unknown);
    assert_eq!(clob.location.name, "*");
}

#[test]
fn canonical_memory_keys_preserve_native_incarnation_and_member_lifetime() {
    use tcl_names::namespace::SourceNamespaceKey;
    use tcl_names::place::{CellGeneration, CellOwner};
    use tcl_runtime_api::native_compilation::{NativeInterpreterIdentity, NativeNamespaceContext};
    let interpreter = NativeInterpreterIdentity {
        owner: NativeInterpreterIdentity::fresh_owner(),
        interpreter: 0,
    };
    let mut first = tcl_names::place::scalar("x", "::same", false);
    first.cell = Some(tcl_names::place::CellIdentity {
        owner: CellOwner::NamespaceIdentity(Box::new(SourceNamespaceKey::Native(
            NativeNamespaceContext {
                interpreter,
                token: 1,
                path: tcl_core_types::ByteNamespacePath::from_segments(["same"]),
            },
        ))),
        name: "x".into(),
        generation: CellGeneration::Incoming,
        interpreter: None,
        storage_domain: None,
        execution: None,
    });
    let mut recreated = first.clone();
    let CellOwner::NamespaceIdentity(namespace) = &mut recreated.cell.as_mut().unwrap().owner
    else {
        unreachable!();
    };
    let SourceNamespaceKey::Native(context) = namespace.as_mut() else {
        unreachable!();
    };
    context.token = 2;
    let mut later_lifetime = first.clone();
    later_lifetime.cell.as_mut().unwrap().generation = CellGeneration::After(9);
    let locations: HashSet<_> = [&first, &recreated, &later_lifetime]
        .into_iter()
        .map(memory_location_of_place)
        .collect();
    assert_eq!(locations.len(), 3);
    assert_ne!(
        memory_location_of_place(&first).storage_key,
        memory_location_of_place(&recreated).storage_key
    );
    assert_ne!(
        memory_location_of_place(&first).storage_key,
        memory_location_of_place(&later_lifetime).storage_key
    );
    let name = memory_location_of_place(&first).name;
    let aliases = AliasSet::new(locations, "native");
    assert!(
        !aliases.contains_name(&name),
        "presentation cannot query native alias facts"
    );
}

#[test]
fn memory_location_ordering_stable() {
    // Presentation remains ordered independently of the exact key inventory.
    let mut set = HashSet::new();
    set.insert(MemoryLocation::new(MemoryLocationKind::Local, "z"));
    set.insert(MemoryLocation::new(MemoryLocationKind::Local, "a"));
    set.insert(MemoryLocation::new(MemoryLocationKind::Global, "m"));
    let aliases = AliasSet::new(set, "presentation");
    let names: Vec<_> = aliases
        .ordered_locations()
        .iter()
        .map(|l| l.name.clone())
        .collect();
    assert_eq!(
        names,
        vec!["a".to_string(), "z".to_string(), "m".to_string()]
    );
}
