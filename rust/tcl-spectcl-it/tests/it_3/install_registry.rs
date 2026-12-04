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

//! A loaded pack set installed over the shipped registry: its commands resolve
//! like any other, the shipped spec wins a collision unless the pack says
//! `-override`, and the overlay is per profile and leaves the plain registry
//! alone.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use tcl_registry::CommandRegistry;
use tcl_spectcl::discovery::{Origin, PackFile, Tier};
use tcl_spectcl::install::registry_for_dialect_with_packs;
use tcl_spectcl::pack::PackSet;

fn tmpdir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "tcl-spectcl-install-{name}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn pack_set(dir: &Path, name: &str, source: &str) -> PackSet {
    let path = dir.join(name);
    std::fs::write(&path, source).expect("write pack");
    tcl_spectcl::pack::load(&[PackFile {
        tier: Tier::Workspace,
        path,
        origin: Origin::DotDir,
        dependency_tier: None,
    }])
}

#[test]
fn a_pack_command_becomes_a_registry_command() {
    crate::install_surfaces();
    let dir = tmpdir("install");
    let packs = pack_set(
        &dir,
        "mylib.tclspec",
        "speclib mylib 1 {\n  \
         command mylib::with_var {\n    \
           arity 2..3\n    \
           arg 0 -role VarWrite\n    \
           arg 1 -role Body\n    \
           hover -summary {Run a script with a caller variable bound.}\n  \
         }\n}\n",
    );
    let registry = registry_for_dialect_with_packs("tcl8.6", &packs);

    let spec = registry
        .get("mylib::with_var")
        .expect("the pack command resolves like any other");
    assert_eq!(spec.arity.min, 2);
    assert_eq!(spec.arity.max, 3);
    assert_eq!(
        registry.arg_indices_for_role(
            "mylib::with_var",
            &["counter", "set counter 1"],
            tcl_registry::ArgRole::VarWrite,
        ),
        vec![0],
    );
    assert_eq!(
        registry.arg_indices_for_role(
            "mylib::with_var",
            &["counter", "set counter 1"],
            tcl_registry::ArgRole::Body,
        ),
        vec![1],
    );
    assert!(
        registry.command_names().any(|n| n == "mylib::with_var"),
        "and is enumerable, so completion sees it"
    );
    let semantics = registry.effective_semantics();
    assert!(Arc::ptr_eq(&semantics, &registry.effective_semantics()));
    assert!(semantics.binding_names().contains("::mylib::with_var"));
    let facts = semantics
        .command("mylib::with_var")
        .expect("the effective index includes the installed pack command");
    assert_eq!(facts.traits(), spec.traits);
    assert_eq!(facts.lowering_hook(), spec.lowering_hook);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Metadata-only ambient-package packs participate in the registry overlay.
#[test]
fn a_pack_of_nothing_but_ambient_rows_still_reaches_the_registry() {
    crate::install_surfaces();
    let dir = tmpdir("ambient-only");
    let packs = pack_set(
        &dir,
        "meta.tclspec",
        "speclib meta 1.2 {\n  ambient_package Tk 8.6\n}\n",
    );
    assert!(
        !packs.is_empty(),
        "a pack declaring an ambient floor is not an empty pack"
    );
    let registry = registry_for_dialect_with_packs("tcl8.6", &packs);
    assert_eq!(
        registry.ambient_package_floor("Tk"),
        Some("8.6"),
        "the floor survives a pack that declares no commands"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// An alias whose bundled stamp the tier admits is specialised as its
/// target, so its row takes the target's compiler from the registry it
/// is installed into.
#[test]
fn an_admitted_alias_stamp_takes_its_targets_compiler() {
    crate::install_surfaces();
    let specs = tmpdir("alias-compiler").join("specs");
    std::fs::create_dir_all(&specs).expect("specs dir");
    std::fs::write(
        specs.join("vendor.tclspec"),
        "speclib vendor 2.0 {\n  command vendor::unpack {\n    arity 1..\n    \
         arg 0 -role Value\n    arg 1 -role VarWrite\n    alias_of lassign\n    \
         codegen_hook -native Lassign\n  }\n}\n",
    )
    .expect("write pack");
    let set = tcl_spectcl::bundled::load_from(&specs);
    let registry = tcl_spectcl::bundled::registry_for_dialect_from("tcl9.0", &set);
    let unpack = registry.get("vendor::unpack").expect("installed");
    assert!(
        unpack.codegen_hook.is_some(),
        "the bundled stamp is admitted"
    );
    assert_eq!(
        unpack.native_compilation,
        registry.get("lassign").unwrap().native_compilation
    );
    assert!(unpack.native_compilation.is_some());
    let _ = std::fs::remove_dir_all(specs.parent().unwrap());
}

/// An `ambient_package` row is not a command, so nothing in the command
/// install path would carry it. This is the whole journey: pack source →
/// overlaid registry → the floor the analyser reads.
#[test]
fn an_ambient_package_row_reaches_the_overlaid_registry() {
    crate::install_surfaces();
    let dir = tmpdir("ambient");
    let packs = pack_set(
        &dir,
        "amb.tclspec",
        "speclib amb 1.2 {\n  ambient_package Tk 8.6\n  command demo { arity 1 }\n}\n",
    );
    let registry = registry_for_dialect_with_packs("tcl8.6", &packs);
    assert_eq!(registry.ambient_package_floor("Tk"), Some("8.6"));
    assert_eq!(registry.ambient_package_floor("Itcl"), None);
    assert_eq!(
        tcl_registry::model::static_context_for("tcl8.6")
            .commands()
            .ambient_package_floor("Tk"),
        None,
        "the un-overlaid registry is untouched"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_empty_pack_set_is_the_plain_profile_registry() {
    crate::install_surfaces();
    let empty = PackSet::default();
    let handle = registry_for_dialect_with_packs("tcl8.6", &empty);
    assert!(std::ptr::eq::<CommandRegistry>(
        handle.as_ref(),
        tcl_registry::model::static_context_for("tcl8.6")
            .commands()
            .as_ref(),
    ));
}

#[test]
fn installing_packs_does_not_disturb_the_plain_registry() {
    crate::install_surfaces();
    let dir = tmpdir("isolation");
    let packs = pack_set(
        &dir,
        "loud.tclspec",
        "speclib loud 1 {\n  command lsort -override { arity 99 }\n}\n",
    );
    let _ = registry_for_dialect_with_packs("tcl8.6", &packs);
    assert_ne!(
        tcl_registry::model::static_context_for("tcl8.6")
            .commands()
            .get("lsort")
            .expect("lsort")
            .arity
            .min,
        99,
        "the un-overlaid cache entry is a different registry"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A pack describes commands; it never authors their compilers. What a
/// fresh interpreter with the pack loaded compiles each with is derived:
/// an override is the shipped command, so it keeps the shipped compile
/// procedure; a command the pack adds (a `proc` or an extension's
/// `Tcl_CreateObjCommand`) has none, so it is a generic invocation; and an
/// alias with no admitted stamp is an alias command, which none compiles.
#[test]
fn pack_rows_take_the_compilers_a_fresh_interpreter_holds() {
    use tcl_registry::native_compilation::NativeCompilationGrammar;
    crate::install_surfaces();
    let dir = tmpdir("compilers");
    let packs = pack_set(
        &dir,
        "rows.tclspec",
        "speclib rows 1 {\n  \
         command llength -override {\n    arity 1\n    arg 0 -role Value\n  }\n  \
         command rows::added {\n    arity 1\n    arg 0 -role Value\n  }\n  \
         command rows::unpack {\n    arity 1..\n    alias_of lassign\n  }\n\
         }\n",
    );
    let shipped = tcl_registry::model::static_context_for("tcl8.6").commands();
    let registry = registry_for_dialect_with_packs("tcl8.6", &packs);
    let row = |name: &str| registry.get(name).expect(name).native_compilation;
    assert_eq!(
        row("llength"),
        shipped.get("llength").unwrap().native_compilation,
        "an override keeps the shipped compiler"
    );
    assert!(row("llength").is_some());
    for added in ["rows::added", "rows::unpack"] {
        assert_eq!(
            row(added).map(|spec| spec.grammar),
            Some(NativeCompilationGrammar::NoHook),
            "{added}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn packs_layer_per_profile_not_globally() {
    crate::install_surfaces();
    let dir = tmpdir("profiles");
    let packs = pack_set(
        &dir,
        "mylib.tclspec",
        "speclib mylib 1 {\n  command mylib::everywhere { arity 1 }\n}\n",
    );
    for dialect in ["tcl8.6", "tcl9.0", "f5-irules"] {
        let registry = registry_for_dialect_with_packs(dialect, &packs);
        assert!(
            registry.get("mylib::everywhere").is_some(),
            "pack missing from {dialect}"
        );
        assert_eq!(
            registry.profile().map(|p| p.name),
            Some(tcl_spectcl::environment::profile_for_dialect(dialect).name),
            "the profile stamp survives the overlay"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn shipped_wins_a_collision_unless_the_pack_says_override() {
    crate::install_surfaces();
    let dir = tmpdir("collision");
    let polite = pack_set(
        &dir,
        "polite.tclspec",
        "speclib polite 1 {\n  command lsort { arity 99 }\n}\n",
    );
    let registry = registry_for_dialect_with_packs("tcl8.6", &polite);
    let shipped = tcl_registry::model::static_context_for("tcl8.6")
        .commands()
        .get("lsort")
        .expect("shipped lsort");
    assert_eq!(
        registry.get("lsort").expect("lsort").arity,
        shipped.arity,
        "the shipped spec is untouched"
    );
    let notices = tcl_spectcl::pack::collision_notices(&polite, &registry);
    assert_eq!(notices.len(), 1, "{notices:#?}");
    assert!(notices[0].message.contains("shipped spec wins"));

    let bold = pack_set(
        &dir,
        "bold.tclspec",
        "speclib bold 1 {\n  command lsort -override { arity 99 }\n}\n",
    );
    let overridden = registry_for_dialect_with_packs("tcl8.6", &bold);
    assert_eq!(
        overridden.get("lsort").expect("lsort").arity.min,
        99,
        "`-override` replaces it"
    );
    let notices = tcl_spectcl::pack::collision_notices(&bold, &overridden);
    assert!(notices[0].message.contains("replaces the shipped command"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_same_pack_set_resolves_to_the_same_registry() {
    crate::install_surfaces();
    let dir = tmpdir("identity");
    let source = "speclib mylib 1 {\n  command mylib::same { arity 1 }\n}\n";
    let a = pack_set(&dir, "a.tclspec", source);
    let b = pack_set(&dir, "a.tclspec", source);
    assert_eq!(a.key, b.key);
    assert!(Arc::ptr_eq(
        &registry_for_dialect_with_packs("tcl8.6", &a),
        &registry_for_dialect_with_packs("tcl8.6", &b),
    ));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The install holds the capability gate as well as the stamp gate: a transitive
/// or development dependency's `alias_of` is dropped from the installed command,
/// which is kept, while the same declaration from a direct dependency, the root
/// or a pack no package ships stays.
#[test]
fn the_install_assertion_holds_the_capability_gate_too() {
    use tcl_dialect::model::DependencyTier::{Development, Direct, Root, Transitive};
    crate::install_surfaces();
    let dir = tmpdir("gates");
    let path = dir.join("aliased.tclspec");
    std::fs::write(
        &path,
        "speclib aliased 1 {\n  command aliased::unpack {\n    arity 2..\n    \
         alias_of lassign\n  }\n}\n",
    )
    .expect("write pack");
    for (tier, passes) in [
        (None, true),
        (Some(Root), true),
        (Some(Direct), true),
        (Some(Transitive), false),
        (Some(Development), false),
    ] {
        let packs = tcl_spectcl::pack::load(&[PackFile {
            tier: Tier::Workspace,
            path: path.clone(),
            origin: Origin::DotDir,
            dependency_tier: tier,
        }]);
        let registry = registry_for_dialect_with_packs("tcl9.0", &packs);
        assert_eq!(
            registry
                .get("aliased::unpack")
                .expect("the command itself is kept")
                .alias_of
                .is_some(),
            passes,
            "{tier:?}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
