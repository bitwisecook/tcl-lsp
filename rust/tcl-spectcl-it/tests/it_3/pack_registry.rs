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

//! Loading pack files into a set against the live registry: files naming one
//! `speclib` merge, a nearer tier shadows a farther one, loader notices carry
//! their file and line, and a source an included file supplies is read from the
//! provider the host owns.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use tcl_dialect::model::WorkspaceTrust;
use tcl_lsp_core::vfs::{MemoryStore, SourceStore};
use tcl_spectcl::bundled::{
    load_discovered_configuration_with_studio_sources_and_inputs_in,
    load_discovered_with_studio_sources_and_inputs_in,
};
use tcl_spectcl::discovery::{
    DiscoveryOptions, Origin, PackFile, Tier, discover_configuration_with_active_studio_in,
};
use tcl_spectcl::pack::{PackNotice, Severity, check_buffer, load};

fn tmpdir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "tcl-spectcl-pack-{name}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn write(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("parent");
    }
    std::fs::write(&path, body).expect("write");
    path
}

fn workspace_file(path: PathBuf) -> PackFile {
    PackFile {
        tier: Tier::Workspace,
        path,
        origin: Origin::DotDir,
        dependency_tier: None,
    }
}

#[test]
fn check_buffer_reports_notices_over_the_buffer_text() {
    crate::install_surfaces();
    let pack = "speclib mylib 1 {\n    command mylib::x {\n        arity 1\n    }\n}\n";
    let edited = format!("{pack}a_word_only_this_edit_carries\n");
    let file = PackFile {
        tier: Tier::Workspace,
        path: PathBuf::from("/buffer/mylib.tclspec"),
        origin: Origin::DotDir,
        dependency_tier: None,
    };
    assert_eq!(
        check_buffer(file.clone(), pack, WorkspaceTrust::Trusted),
        [] as [PackNotice; 0]
    );
    let notices = check_buffer(file, &edited, WorkspaceTrust::Trusted);
    let [notice] = notices.as_slice() else {
        panic!("{notices:#?}");
    };
    assert_eq!(notice.path, PathBuf::from("/buffer/mylib.tclspec"));
    assert_eq!(notice.line, 6);
    assert!(notice.message.contains("a_word_only_this_edit_carries"));
    let subject = notice.subject.as_ref().expect("a loader subject");
    assert_eq!(subject.image().try_text().unwrap(), edited);
}

#[test]
fn merged_sets_retain_load_failures_even_before_a_pack_names_itself() {
    crate::install_surfaces();
    let dir = tmpdir("load-errors");
    let unsupported = write(&dir, "unsupported.tclspec", "speclib demo 99.0 {}");
    let broken = write(&dir, "broken.tclspec", "error before_header");
    let empty = write(&dir, "empty.tclspec", "speclib empty 2.0 {}");
    let set = load(&[
        workspace_file(unsupported.clone()),
        workspace_file(broken.clone()),
        workspace_file(empty.clone()),
    ]);
    assert_eq!(set.load_errors.len(), 2, "{set:#?}");
    assert_eq!(
        set.load_errors[0],
        (
            unsupported,
            tcl_spectcl::LoadError::UnsupportedMajor("99.0".to_owned())
        )
    );
    assert_eq!(set.load_errors[1].0, broken);
    assert!(matches!(
        set.load_errors[1].1,
        tcl_spectcl::LoadError::EvaluationFailed(_)
    ));
    assert!(set.packs.iter().any(|pack| pack.files.contains(&empty)));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn files_naming_one_speclib_merge_into_one_pack() {
    crate::install_surfaces();
    let dir = tmpdir("merge");
    let a = write(
        &dir,
        "a.tclspec",
        "speclib mylib 1 {\n  command mylib::alpha { arity 1 }\n}\n",
    );
    let b = write(
        &dir,
        "b.tclspec",
        "speclib mylib 1 {\n  command mylib::beta { arity 2 }\n}\n",
    );

    let set = load(&[workspace_file(b), workspace_file(a)]);
    assert_eq!(set.packs.len(), 1, "{:#?}", set.packs);
    let pack = &set.packs[0];
    assert_eq!(pack.name, "mylib");
    assert_eq!(pack.files.len(), 2);
    // Merge order is sorted path order regardless of the order in.
    assert!(pack.files[0].ends_with("a.tclspec"));
    let names: Vec<&str> = pack.commands.iter().map(|c| c.spec.name).collect();
    assert_eq!(names, vec!["mylib::alpha", "mylib::beta"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_command_defined_twice_in_one_pack_is_a_notice_and_the_first_wins() {
    crate::install_surfaces();
    let dir = tmpdir("dupe");
    let a = write(
        &dir,
        "a.tclspec",
        "speclib mylib 1 {\n  command mylib::dup { arity 1 }\n}\n",
    );
    let b = write(
        &dir,
        "b.tclspec",
        "speclib mylib 1 {\n  command mylib::dup { arity 9 }\n}\n",
    );

    let set = load(&[workspace_file(a), workspace_file(b.clone())]);
    let pack = &set.packs[0];
    assert_eq!(pack.commands.len(), 1, "first definition wins");
    assert_eq!(pack.commands[0].spec.arity.min, 1);
    let dupe: Vec<&PackNotice> = set
        .notices
        .iter()
        .filter(|n| n.message.contains("already defined"))
        .collect();
    assert_eq!(dupe.len(), 1, "{:#?}", set.notices);
    assert_eq!(dupe[0].path, b, "the notice lands on the losing file");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn distinct_speclib_names_stay_distinct_packs() {
    crate::install_surfaces();
    let dir = tmpdir("distinct");
    let a = write(
        &dir,
        "a.tclspec",
        "speclib alpha 1 {\n  command a::one { arity 1 }\n}\n",
    );
    let b = write(
        &dir,
        "b.tclspec",
        "speclib beta 1 {\n  command b::one { arity 1 }\n}\n",
    );
    let set = load(&[workspace_file(a), workspace_file(b)]);
    let names: Vec<&str> = set.packs.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, vec!["alpha", "beta"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_nearer_tier_shadows_the_whole_pack_and_says_so() {
    crate::install_surfaces();
    let dir = tmpdir("tiers");
    let ws = write(
        &dir,
        "ws/mylib.tclspec",
        "speclib mylib 1 {\n  command mylib::ws { arity 1 }\n}\n",
    );
    let studio = write(
        &dir,
        "studio/mylib.tclspec",
        "speclib mylib 1 {\n  command mylib::live { arity 2 }\n}\n",
    );
    let user = write(
        &dir,
        "user/mylib.tclspec",
        "speclib mylib 1 {\n  command mylib::user { arity 1 }\n}\n",
    );
    let set = load(&[
        PackFile {
            tier: Tier::StudioOverride,
            path: studio,
            origin: Origin::StudioOverride,
            dependency_tier: None,
        },
        workspace_file(ws.clone()),
        PackFile {
            tier: Tier::User,
            path: user.clone(),
            origin: Origin::UserDir,
            dependency_tier: None,
        },
    ]);
    assert_eq!(set.packs.len(), 1);
    let names: Vec<&str> = set.packs[0].commands.iter().map(|c| c.spec.name).collect();
    assert_eq!(names, vec!["mylib::live"]);
    assert!(
        set.notices
            .iter()
            .any(|n| n.path == user && n.message.contains("is not loaded"))
            && set
                .notices
                .iter()
                .any(|n| n.path == ws && n.message.contains("Spec Studio override")),
        "{:#?}",
        set.notices
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn loader_notices_carry_their_file_and_line() {
    crate::install_surfaces();
    let dir = tmpdir("notices");
    let a = write(
        &dir,
        "a.tclspec",
        "speclib mylib 1 {\n  command mylib::x {\n    nonsense 1\n  }\n}\n",
    );
    let set = load(&[workspace_file(a.clone())]);
    let notice = set
        .notices
        .iter()
        .find(|n| n.message.contains("nonsense"))
        .unwrap_or_else(|| panic!("{:#?}", set.notices));
    assert_eq!(notice.path, a);
    assert_eq!(notice.line, 3);
    assert_eq!(notice.severity, Severity::Warning);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_set_key_tracks_content_and_never_collides_with_empty() {
    crate::install_surfaces();
    let dir = tmpdir("key");
    let a = write(
        &dir,
        "a.tclspec",
        "speclib mylib 1 {\n  command mylib::x { arity 1 }\n}\n",
    );
    let before = load(&[workspace_file(a.clone())]).key;
    assert_ne!(
        before, 0,
        "a non-empty set never keys as the empty identity"
    );
    assert_eq!(
        before,
        load(&[workspace_file(a.clone())]).key,
        "the key is stable for unchanged content"
    );
    write(
        &dir,
        "a.tclspec",
        "speclib mylib 1 {\n  command mylib::x { arity 2 }\n}\n",
    );
    assert_ne!(before, load(&[workspace_file(a)]).key, "an edit rekeys");
    assert_eq!(load(&[]).key, 0);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A store holding a pack that `include`s one file, discovered as a configured
/// pack so the load keeps the owned provider the include is read through.
fn included_store(root_source: &[u8]) -> (Arc<MemoryStore>, DiscoveryOptions) {
    let store = Arc::new(MemoryStore::new());
    store.upsert("/actual/root.tclspec", root_source.to_vec());
    let options = DiscoveryOptions {
        workspace_roots: vec![PathBuf::from("/actual")],
        configured: vec![PathBuf::from("/actual/root.tclspec")],
        skip_user_tier: true,
        ..DiscoveryOptions::default()
    };
    (store, options)
}

fn load_configured(
    store: &Arc<MemoryStore>,
    options: &DiscoveryOptions,
) -> (
    tcl_spectcl::pack::PackSet,
    tcl_spectcl::pack::LoadedSourceInputs,
) {
    let discovery = discover_configuration_with_active_studio_in(store.as_ref(), options, &[]);
    let reader: Arc<dyn SourceStore> = store.clone();
    load_discovered_configuration_with_studio_sources_and_inputs_in(
        reader,
        &discovery,
        &[],
        WorkspaceTrust::Trusted,
    )
}

#[test]
fn included_provider_image_changes_set_key_and_is_retained_for_publication() {
    crate::install_surfaces();
    let (store, options) = included_store(b"speclib demo 2.0 {include child}");
    store.upsert("/actual/child", b"command first {arity 1}".to_vec());
    let (first, first_inputs) = load_configured(&store, &options);
    assert!(
        first
            .packs
            .iter()
            .any(|pack| pack.command("first").is_some()),
        "{:?}",
        first.notices
    );
    let paths = first_inputs.retained_paths();
    let selected = first_inputs.selected(&paths).unwrap();
    assert!(selected.iter().any(
        |(origin, image)| origin.path() == Path::new("/actual/child")
            && *image == b"command first {arity 1}"
    ));
    store.upsert("/actual/child", b"command second {arity 2}".to_vec());
    let (second, second_inputs) = load_configured(&store, &options);
    assert_ne!(first.key, second.key);
    assert!(
        second
            .packs
            .iter()
            .any(|pack| pack.command("second").is_some())
    );
    let second_paths = second_inputs.retained_paths();
    let selected = second_inputs.selected(&second_paths).unwrap();
    assert!(
        selected
            .iter()
            .any(|(_, image)| *image == b"command second {arity 2}")
    );
    assert!(
        !selected
            .iter()
            .any(|(_, image)| *image == b"command first {arity 1}")
    );
}

#[test]
fn helper_and_computed_include_invocations_retain_actual_dependency_images() {
    crate::install_surfaces();
    for source in [
        "speclib demo 2.0 {proc add {} {include child}; add}",
        "speclib demo 2.0 {set word include; set file child; $word $file}",
    ] {
        let (store, options) = included_store(source.as_bytes());
        store.upsert("/actual/child", b"command actual {arity 1}".to_vec());
        let (loaded, inputs) = load_configured(&store, &options);
        assert!(
            loaded
                .packs
                .iter()
                .any(|pack| pack.command("actual").is_some()),
            "{source}: {:?}",
            loaded.notices
        );
        let paths = inputs.retained_paths();
        let selected = inputs.selected(&paths).unwrap();
        assert!(selected.iter().any(
            |(origin, image)| origin.path() == Path::new("/actual/child")
                && *image == b"command actual {arity 1}"
        ));
    }
}

#[test]
fn unavailable_borrowed_resolver_does_not_poison_a_clean_unrelated_pack() {
    crate::install_surfaces();
    let store = MemoryStore::new();
    let file = PackFile {
        path: "/foreign/clean.tclspec".into(),
        tier: Tier::Workspace,
        origin: Origin::Setting,
        dependency_tier: None,
    };
    store.upsert(
        file.path.clone(),
        b"speclib clean 2.0 {command unrelated {arity 1}}".to_vec(),
    );
    let (loaded, inputs) = load_discovered_with_studio_sources_and_inputs_in(
        &store,
        std::slice::from_ref(&file),
        &[],
        WorkspaceTrust::Trusted,
    );
    assert!(
        loaded
            .packs
            .iter()
            .any(|pack| pack.command("unrelated").is_some())
    );
    assert!(
        !loaded
            .notices
            .iter()
            .any(|notice| notice.message.contains("owned source-provider reader"))
    );
    assert!(inputs.selected(&inputs.retained_paths()).is_some());
}
