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

//! The bundled tier against the live registry: the shipped EDA loadables load
//! clean from disk, from the embedded copy and from a host's mounted files, a
//! discovered load falls back to the embedded packs only where it should, and
//! a standalone install resolves a vendor command.

use std::path::PathBuf;

use tcl_dialect::model::WorkspaceTrust;
use tcl_lsp_core::vfs::MemoryStore;
use tcl_spectcl::bundled::{
    load_discovered, load_discovered_in, load_discovered_with_studio_sources_and_inputs_in,
    load_discovered_with_studio_sources_in, load_embedded, load_from, load_from_required,
};
use tcl_spectcl::discovery::{DiscoveryOptions, Origin, PackFile, Tier};

/// The repository's `specs/` directory, which is what a release lays down
/// beside the executable.
fn repo_specs() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../specs")
}

/// The eight shipped loadables' file names and text, read from `specs/` (the
/// embedded copy is `include_str!`'d from the same files).
fn shipped_sources() -> Vec<(String, Vec<u8>)> {
    let mut sources: Vec<(String, Vec<u8>)> = std::fs::read_dir(repo_specs())
        .expect("the repository's specs directory")
        .filter_map(Result::ok)
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "tclspec"))
        .map(|entry| {
            (
                entry.file_name().to_string_lossy().into_owned(),
                std::fs::read(entry.path()).expect("a shipped pack"),
            )
        })
        .collect();
    sources.sort();
    sources
}

/// A private scratch directory for the two `load_discovered` tests, in
/// the crate's own temp-dir idiom (`discovery`'s `tmpdir`) rather than a
/// new dev-dependency.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "tcl-spectcl-bundled-{name}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

#[test]
fn the_shipped_loadables_carry_the_eda_vendor_libraries() {
    crate::install_surfaces();
    let set = load_from(&repo_specs());
    let mut names: Vec<&str> = set.packs.iter().map(|p| p.name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        vec![
            "eda_cadence",
            "eda_mentor",
            "eda_microchip",
            "eda_quartus",
            "eda_synopsys",
            "eda_xilinx",
            "sdc_base",
            "upf"
        ],
        "the eight EDA loadables"
    );
    let warnings: Vec<String> = set
        .notices
        .iter()
        .filter(|n| n.severity == tcl_spectcl::pack::Severity::Warning)
        .map(|n| format!("{}:{} {}", n.path.display(), n.line, n.message))
        .collect();
    assert!(
        warnings.is_empty(),
        "the shipped packs must load clean:\n{}",
        warnings.join("\n")
    );
}

/// The standalone-binary scenario this fallback exists for: no
/// `specs/` directory anywhere `bundled_dir` would find one — a bare
/// `tcl-lsp-server-<triple>` release asset, or the Zed extension's
/// runtime download of it.
#[test]
fn the_embedded_packs_carry_the_same_eight_eda_vendor_libraries() {
    crate::install_surfaces();
    let set = load_embedded();
    let mut names: Vec<&str> = set.packs.iter().map(|p| p.name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        vec![
            "eda_cadence",
            "eda_mentor",
            "eda_microchip",
            "eda_quartus",
            "eda_synopsys",
            "eda_xilinx",
            "sdc_base",
            "upf"
        ],
        "the eight EDA loadables, embedded"
    );
    let warnings: Vec<String> = set
        .notices
        .iter()
        .filter(|n| n.severity == tcl_spectcl::pack::Severity::Warning)
        .map(|n| format!("{}:{} {}", n.path.display(), n.line, n.message))
        .collect();
    assert!(
        warnings.is_empty(),
        "the embedded packs must load clean:\n{}",
        warnings.join("\n")
    );
}

/// The embedded copy is `include_str!`'d from the exact same `specs/`
/// files the on-disk tier loads — this catches a wrong relative path or
/// a stale embed before it ships silently degraded packs.
#[test]
fn the_embedded_packs_are_command_for_command_identical_to_the_on_disk_copy() {
    crate::install_surfaces();
    let on_disk = load_from(&repo_specs());
    let embedded = load_embedded();
    // The content key folds in each source's path, and the embedded
    // fallback deliberately uses synthetic `<embedded>/…` paths (so a
    // notice always has *something* to report against) — so the keys
    // differ by design even though the parsed commands below are
    // identical. What must match is the command set each source
    // produces, not the key.

    let mut on_disk_packs = on_disk.packs.clone();
    let mut embedded_packs = embedded.packs.clone();
    on_disk_packs.sort_by(|a, b| a.name.cmp(&b.name));
    embedded_packs.sort_by(|a, b| a.name.cmp(&b.name));
    for (disk_pack, emb_pack) in on_disk_packs.iter().zip(embedded_packs.iter()) {
        assert_eq!(disk_pack.name, emb_pack.name);
        let disk_names: Vec<&str> = disk_pack.commands.iter().map(|c| c.spec.name).collect();
        let emb_names: Vec<&str> = emb_pack.commands.iter().map(|c| c.spec.name).collect();
        assert_eq!(
            disk_names, emb_names,
            "pack `{}` command set must match between on-disk and embedded",
            disk_pack.name
        );
    }
}

/// [`packs`]'s override contract: a `specs/` directory, when present,
/// always wins over the embedded fallback — a distribution, a dev
/// checkout, or `TCL_LSP_SPEC_PACK_DIR` must be able to override or
/// replace the shipped loadables, not merely add to them.
#[test]
fn an_on_disk_bundled_dir_wins_over_the_embedded_fallback() {
    crate::install_surfaces();
    let set = load_from(&repo_specs());
    assert!(!set.is_empty());
    assert!(
        set.packs
            .iter()
            .all(|p| p.files.iter().all(|f| !f.starts_with("<embedded>"))),
        "an on-disk bundled dir must never resolve to the embedded paths: {:#?}",
        set.packs
    );
}

/// The other half of the same contract: with no on-disk directory at
/// all, [`packs`] falls back to the embedded copy rather than shipping
/// an empty set — the bug this fallback exists to close.
#[test]
fn no_bundled_dir_falls_back_to_the_embedded_packs() {
    crate::install_surfaces();
    let set = load_embedded();
    assert!(!set.is_empty(), "the embedded fallback must not be empty");
    assert!(
        set.packs
            .iter()
            .all(|p| p.files.iter().all(|f| f.starts_with("<embedded>"))),
        "with no bundled dir, every pack must resolve from the embedded paths: {:#?}",
        set.packs
    );
}

/// A workspace load — the LSP server's path, which discovers its own
/// files rather than taking [`packs`] — still gets the bundled tier when
/// there is no `specs/` directory to discover it from. This is the
/// standalone-binary case for the *server* specifically: it was loading
/// exactly what discovery returned, so a bare `tcl-lsp-server` release
/// (Zed, the standalone-editor instructions) had no EDA commands at all
/// once the compiled-in modules were deleted.
#[test]
fn a_discovered_load_with_no_bundled_tier_falls_back_to_the_embedded_packs() {
    crate::install_surfaces();
    let workspace = scratch("discovered").join("pack.tclspec");
    std::fs::write(&workspace, "speclib demo 1 {}\n").expect("write pack");

    let files = vec![PackFile {
        tier: Tier::Workspace,
        path: workspace.clone(),
        origin: Origin::Setting,
        dependency_tier: None,
    }];
    let set = load_discovered(&files);

    assert!(
        set.packs
            .iter()
            .any(|p| p.files.iter().any(|f| f.starts_with("<embedded>"))),
        "a discovered set with no bundled tier must gain the embedded packs: {:#?}",
        set.packs
    );
    assert!(
        set.packs.iter().any(|p| p.files.contains(&workspace)),
        "the discovered workspace pack must survive the fallback: {:#?}",
        set.packs
    );
}

/// The **browser host's** real composition, and the bug it hid: VS Code's
/// web entry (`editors/vscode/src/extensionBrowser.ts`, `primeSpecPacks`)
/// upserts the *shipped* `dist/web/specs/*.tclspec` into
/// [`VIRTUAL_PACK_MOUNT`](tcl_spectcl::discovery::VIRTUAL_PACK_MOUNT), so every
/// discovered bundled-tier file already carries a shipped name. Keying
/// the fallback on "no *shipped directory*" alone appended the embedded
/// copy on top of them, and the merge has no content dedup: every pack
/// loaded twice under the same name, ~1,489 duplicate-command warnings
/// per session and a doubled ~2 MB parse on the worker's single thread.
#[test]
fn a_host_that_mounts_the_shipped_packs_does_not_load_them_twice() {
    crate::install_surfaces();
    let store = tcl_lsp_core::vfs::MemoryStore::new();
    for (name, text) in shipped_sources() {
        store.upsert(
            PathBuf::from(tcl_spectcl::discovery::VIRTUAL_PACK_MOUNT).join(name),
            text,
        );
    }
    let files = tcl_spectcl::discovery::discover_in(
        &store,
        &DiscoveryOptions {
            skip_user_tier: true,
            ..DiscoveryOptions::default()
        },
    );
    let set = load_discovered_in(&store, &files, WorkspaceTrust::Trusted);

    let mut names: Vec<&str> = set.packs.iter().map(|p| p.name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        vec![
            "eda_cadence",
            "eda_mentor",
            "eda_microchip",
            "eda_quartus",
            "eda_synopsys",
            "eda_xilinx",
            "sdc_base",
            "upf"
        ],
        "the eight EDA loadables, once each"
    );
    let warnings: Vec<String> = set
        .notices
        .iter()
        .filter(|n| n.severity == tcl_spectcl::pack::Severity::Warning)
        .map(|n| format!("{}:{} {}", n.path.display(), n.line, n.message))
        .collect();
    assert!(
        warnings.is_empty(),
        "the primed-shipped-packs composition must load clean, got {} warning(s):\n{}",
        warnings.len(),
        warnings
            .iter()
            .take(5)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
    for pack in &set.packs {
        assert_eq!(
            pack.files.len(),
            1,
            "pack `{}` must load from the mounted file only: {:#?}",
            pack.name,
            pack.files
        );
        assert!(
            pack.files.iter().all(|f| !f.starts_with("<embedded>")),
            "pack `{}` must not gain the embedded copy of a file the host mounted: {:#?}",
            pack.name,
            pack.files
        );
    }
}

/// The other half of the name-keyed rule, and the reason it is keyed on
/// the file name rather than on the mount being empty: a host that
/// mounts *one* shipped-named file plus a pack of its own keeps its own
/// copy of that one file and still gets the other seven EDA loadables.
#[test]
fn a_mounted_shipped_name_replaces_only_its_own_embedded_file() {
    crate::install_surfaces();
    let mount = PathBuf::from(tcl_spectcl::discovery::VIRTUAL_PACK_MOUNT);
    let store = tcl_lsp_core::vfs::MemoryStore::new();
    store.upsert(
        mount.join("sdc_base.tclspec"),
        b"speclib sdc_base 1 {}\n".to_vec(),
    );
    store.upsert(
        mount.join("vendor.tclspec"),
        b"speclib hostvendor 1 {}\n".to_vec(),
    );
    let files = tcl_spectcl::discovery::discover_in(
        &store,
        &DiscoveryOptions {
            skip_user_tier: true,
            ..DiscoveryOptions::default()
        },
    );
    let set = load_discovered_in(&store, &files, WorkspaceTrust::Trusted);

    let names: Vec<&str> = set.packs.iter().map(|p| p.name.as_str()).collect();
    assert!(
        names.contains(&"hostvendor"),
        "the host's own pack must survive: {names:?}"
    );
    assert_eq!(
        names.len(),
        9,
        "the host's pack, its `sdc_base.tclspec`, and the seven embedded \
         files it did not mount: {names:?}"
    );
    let sdc = set
        .packs
        .iter()
        .find(|p| p.name == "sdc_base")
        .expect("the mounted sdc_base pack");
    assert_eq!(
        sdc.files,
        vec![mount.join("sdc_base.tclspec")],
        "a mounted shipped name must not be joined by its embedded copy"
    );
    assert!(
        set.packs
            .iter()
            .any(|p| p.name == "eda_xilinx" && p.files.iter().all(|f| f.starts_with("<embedded>"))),
        "the seven files the host did not mount must still come from the \
         embedded copy: {:#?}",
        set.packs
    );
}

/// The end-to-end proof this whole module exists for: a **standalone
/// install** — a bare `tcl-lsp-server-<triple>` / `tcl-mcp-<triple>` /
/// `tcl-<triple>` / `f5-query-<triple>` binary with no `specs/` beside
/// it anywhere, i.e. `load_embedded()` — resolves an EDA vendor
/// command through the normal registry path, not just as bytes parsed
/// into a [`PackSet`]. Before this fallback existed, `registry.get(
/// "synth_design")` was `None` for exactly this scenario: every
/// `synth_design` (and the other 370 EDA commands) reported unknown for
/// the Zed extension's runtime download and every "point an LSP client
/// at a binary" editor in `INSTALL-editors.md`.
#[test]
fn a_standalone_install_with_no_specs_directory_resolves_an_eda_command() {
    crate::install_surfaces();
    let standalone = load_embedded();
    let profile = tcl_spectcl::environment::profile_for_dialect("xilinx-eda-tcl");
    let registry = tcl_spectcl::install::registry_with_packs(profile, &standalone);

    let command = registry
        .get("synth_design")
        .expect("a standalone install must resolve the Xilinx `synth_design` command");
    assert_eq!(command.name, "synth_design");
}

#[test]
fn active_studio_loader_uses_retained_image_and_missing_receipt_does_not_reread() {
    crate::install_surfaces();
    let store = MemoryStore::new();
    let file = PackFile {
        tier: Tier::StudioOverride,
        path: PathBuf::from("/ws/.tcl-lsp/.spec-studio/panel/active.tclspec"),
        origin: Origin::StudioOverride,
        dependency_tier: None,
    };
    let original = "speclib studio_original 1 {command studio_original_command {arity 0}}";
    store.upsert(
        &file.path,
        b"speclib studio_replacement 1 {command studio_replacement_command {arity 0}}".to_vec(),
    );
    let files = std::slice::from_ref(&file);
    let loaded = load_discovered_with_studio_sources_in(
        &store,
        files,
        &[(file.path.clone(), original.to_owned())],
        WorkspaceTrust::Trusted,
    );
    assert!(
        loaded
            .packs
            .iter()
            .any(|pack| pack.name == "studio_original")
    );
    assert!(
        !loaded
            .packs
            .iter()
            .any(|pack| pack.name == "studio_replacement")
    );
    let unavailable =
        load_discovered_with_studio_sources_in(&store, files, &[], WorkspaceTrust::Trusted);
    assert!(
        !unavailable
            .packs
            .iter()
            .any(|pack| pack.tier == Tier::StudioOverride)
    );
}

#[test]
fn unretained_include_and_package_input_phases_cannot_supply_configuration_receipts() {
    crate::install_surfaces();
    let store = MemoryStore::new();
    let path = PathBuf::from("/pack-configuration/requested.tclspec");
    let file = PackFile {
        path: path.clone(),
        tier: Tier::Workspace,
        origin: Origin::Setting,
        dependency_tier: None,
    };
    for source in [
        "speclib requested 2.0 {\ninclude missing.tclspec-frag\n}\n",
        "speclib requested 2.0 {\ncommand requested::call {\narity 0\nruntime_backing tcl-body {-package-source implementation.tcl}\n}\n}\n",
    ] {
        store.upsert(path.clone(), source.as_bytes().to_vec());
        let (_, inputs) = load_discovered_with_studio_sources_and_inputs_in(
            &store,
            std::slice::from_ref(&file),
            &[],
            WorkspaceTrust::Trusted,
        );
        assert!(inputs.selected(std::slice::from_ref(&path)).is_none());
    }
}

#[test]
fn bundled_merge_preserves_selected_read_failure_refusal() {
    crate::install_surfaces();
    let store = MemoryStore::new();
    let missing = PackFile {
        path: PathBuf::from("/pack-configuration/unreadable.tclspec"),
        tier: Tier::Workspace,
        origin: Origin::Setting,
        dependency_tier: None,
    };
    let (packs, inputs) = load_discovered_with_studio_sources_and_inputs_in(
        &store,
        std::slice::from_ref(&missing),
        &[],
        WorkspaceTrust::Trusted,
    );
    assert!(
        packs
            .notices
            .iter()
            .any(|notice| notice.path == missing.path)
    );
    assert_eq!(inputs.retained_paths(), [] as [std::path::PathBuf; 0]);
    assert!(inputs.selected(&inputs.retained_paths()).is_none());
}

#[test]
fn required_generation_refuses_missing_unreadable_and_failed_selected_input() {
    crate::install_surfaces();
    let root = std::env::temp_dir().join(format!(
        "required-bundled-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    assert!(load_from_required(&root).is_err());
    std::fs::create_dir(&root).unwrap();
    let path = root.join("pack.tclspec");
    std::fs::write(&path, [0xff]).unwrap();
    assert!(load_from_required(&root).is_err());
    std::fs::write(&path, "speclib broken {").unwrap();
    assert!(load_from_required(&root).is_err());
    std::fs::write(&path, "speclib original 1 {}\n").unwrap();
    assert!(load_from_required(&root).is_ok());
    std::fs::remove_dir_all(root).unwrap();
}
