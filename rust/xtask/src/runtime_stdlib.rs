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

//! Offline provenance, version, hash, and embedded-file inventory gate for the
//! Tcl script libraries the runtimes embed: each release's pinned library under
//! `rust/tcl-platform/vendor/tcl_library`, and the 9.0.4 read-closure
//! `runtime/rust` embeds, which must be a byte-identical subset of 9.0.4's.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tcl_dialect::TclVersion;

use crate::util::repo_root;

const RELEASES_DIR: &str = "rust/tcl-platform/vendor/tcl_library";
const VENDOR_DIR: &str = "runtime/rust/vendor/tcl_library";
const EMBED_OWNER: &str = "runtime/rust/src/embedded_stdlib.rs";

#[derive(Deserialize)]
struct Manifest {
    schema_version: u32,
    tcl_patchlevel: String,
    source_url: String,
    source_revision: String,
    #[serde(default)]
    revision: Option<String>,
    files: Vec<FileEntry>,
}

#[derive(Deserialize)]
struct FileEntry {
    path: String,
    source: String,
    sha256: String,
    embedded: bool,
}

pub fn run() -> Result<ExitCode> {
    let root = repo_root();
    let mut releases = BTreeMap::new();
    for version in TclVersion::ALL {
        let patchlevel = version.patchlevel();
        let directory = root.join(RELEASES_DIR).join(format!("tcl{patchlevel}"));
        let manifest = checked_manifest(&directory, patchlevel)?;
        let revision = embedded_revision(&manifest);
        if manifest.revision.as_deref() != Some(revision.as_str()) {
            bail!(
                "{}: manifest revision is {:?}, but its files say {revision:?}: re-run \
                 scripts/dev/vendor-tcl-library.py",
                directory.display(),
                manifest.revision
            );
        }
        let library = tcl_platform::bootstrap::library::for_release(patchlevel)
            .with_context(|| format!("tcl-platform has no Tcl {patchlevel} library"))?;
        if library.revision() != revision {
            bail!(
                "tcl-platform tabulates Tcl {patchlevel} as {}",
                library.revision()
            );
        }
        let init = fs::read(directory.join("init.tcl"))?;
        let named = tcl_platform::bootstrap::library::named_release(&init);
        if named != Some(patchlevel) && named != Some(version.version_string()) {
            bail!("Tcl {patchlevel}'s init.tcl requires {named:?}");
        }
        releases.insert(patchlevel, manifest);
    }
    if tcl_platform::bootstrap::library::all().len() != releases.len() {
        bail!("{RELEASES_DIR} holds a library for a release tclvm does not have");
    }

    let expected_patch = TclVersion::V9_0.patchlevel();
    let manifest = checked_manifest(&root.join(VENDOR_DIR), expected_patch)?;
    let pinned: BTreeMap<&str, &str> = releases[expected_patch]
        .files
        .iter()
        .map(|entry| (entry.path.as_str(), entry.sha256.as_str()))
        .collect();
    let mut embedded = BTreeSet::new();
    for entry in &manifest.files {
        if pinned.get(entry.path.as_str()) != Some(&entry.sha256.as_str()) {
            bail!(
                "runtime stdlib {} is not Tcl {expected_patch}'s pinned file",
                entry.path
            );
        }
        if entry.embedded {
            embedded.insert(entry.path.clone());
        }
    }
    let owner =
        fs::read_to_string(root.join(EMBED_OWNER)).context("reading embedded stdlib owner")?;
    let owner_files = embedded_owner_files(&owner)?;
    if embedded != owner_files {
        bail!("embedded stdlib FILES table disagrees with manifest read-closure");
    }
    let readme = fs::read_to_string(root.join(VENDOR_DIR).join("README.md"))?;
    let named = named_patchlevels(&readme);
    if named.len() != 1 || !named.contains(expected_patch) {
        bail!("runtime stdlib README does not identify only Tcl {expected_patch}");
    }
    for (patchlevel, manifest) in &releases {
        eprintln!(
            "release library: Tcl {patchlevel} · {} files · {}",
            manifest.files.len(),
            manifest.revision.as_deref().unwrap_or_default()
        );
    }
    eprintln!(
        "runtime stdlib: Tcl {} · {} embedded files · provenance {}",
        manifest.tcl_patchlevel,
        embedded.len(),
        manifest.source_revision
    );
    Ok(ExitCode::SUCCESS)
}

/// The manifest in `directory`, checked against the files beside it: schema,
/// patchlevel, provenance, each file's hash, and the inventory.
fn checked_manifest(directory: &Path, expected_patch: &str) -> Result<Manifest> {
    let text = fs::read_to_string(directory.join("manifest.json"))
        .with_context(|| format!("reading {}", directory.join("manifest.json").display()))?;
    let manifest: Manifest = serde_json::from_str(&text)
        .with_context(|| format!("parsing {}", directory.join("manifest.json").display()))?;
    if manifest.schema_version != 1 {
        bail!(
            "unsupported library manifest schema {}",
            manifest.schema_version
        );
    }
    if manifest.tcl_patchlevel != expected_patch {
        bail!(
            "{} is Tcl {}, expected {expected_patch}",
            directory.display(),
            manifest.tcl_patchlevel
        );
    }
    if manifest.source_url.is_empty() || manifest.source_revision.len() != 40 {
        bail!("{} has incomplete source provenance", directory.display());
    }
    let mut listed = BTreeSet::new();
    for entry in &manifest.files {
        if entry.path.starts_with('/')
            || entry.path.contains("..")
            || !listed.insert(entry.path.clone())
        {
            bail!("invalid or duplicate library path {:?}", entry.path);
        }
        if entry.source.is_empty() {
            bail!("library path {:?} has no upstream source", entry.path);
        }
        let bytes = fs::read(directory.join(&entry.path))
            .with_context(|| format!("reading library file {}", entry.path))?;
        let mut actual = String::with_capacity(64);
        for byte in Sha256::digest(&bytes) {
            write!(&mut actual, "{byte:02x}").expect("writing a digest to a String cannot fail");
        }
        if actual != entry.sha256 {
            bail!(
                "library hash drift for {}/{}: manifest {}, actual {actual}",
                directory.display(),
                entry.path,
                entry.sha256
            );
        }
    }
    if listed != vendored_files(directory)? {
        bail!("{} manifest file inventory drift", directory.display());
    }
    Ok(manifest)
}

/// The revision the runtimes state of the library they embed: the patchlevel,
/// the first twelve characters of the upstream commit, and the first twelve of
/// the SHA-256 over the embedded files' paths and hashes, so a refreshed file
/// moves it whichever way the refresh was made.
fn embedded_revision(manifest: &Manifest) -> String {
    let mut embedded: Vec<&FileEntry> = manifest.files.iter().filter(|e| e.embedded).collect();
    embedded.sort_by(|a, b| a.path.cmp(&b.path));
    let mut hasher = Sha256::new();
    for entry in embedded {
        hasher.update(format!("{}\t{}\n", entry.path, entry.sha256));
    }
    let mut digest = String::with_capacity(64);
    for byte in hasher.finalize() {
        write!(&mut digest, "{byte:02x}").expect("writing a digest to a String cannot fail");
    }
    format!(
        "{}+{}.{}",
        manifest.tcl_patchlevel,
        &manifest.source_revision[..12],
        &digest[..12]
    )
}

/// Every three-component Tcl patchlevel the text names, so a patchlevel left
/// behind by an earlier vendor refresh fails the gate as loudly as a missing one.
fn named_patchlevels(text: &str) -> BTreeSet<&str> {
    text.match_indices("Tcl ")
        .filter_map(|(index, marker)| {
            let rest = &text[index + marker.len()..];
            let end = rest
                .find(|c: char| !c.is_ascii_digit() && c != '.')
                .unwrap_or(rest.len());
            let token = rest[..end].trim_end_matches('.');
            (token.matches('.').count() == 2).then_some(token)
        })
        .collect()
}

fn vendored_files(directory: &std::path::Path) -> Result<BTreeSet<String>> {
    let mut files = BTreeSet::new();
    collect_files(directory, directory, &mut files)?;
    files.remove("README.md");
    files.remove("manifest.json");
    Ok(files)
}

fn collect_files(
    root: &std::path::Path,
    directory: &std::path::Path,
    files: &mut BTreeSet<String>,
) -> Result<()> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect_files(root, &path, files)?;
        } else {
            files.insert(path.strip_prefix(root)?.to_string_lossy().into_owned());
        }
    }
    Ok(())
}

fn embedded_owner_files(source: &str) -> Result<BTreeSet<String>> {
    let body = source
        .split_once("static FILES")
        .and_then(|(_, tail)| tail.split_once("];").map(|(body, _)| body))
        .ok_or_else(|| anyhow::anyhow!("cannot locate embedded stdlib FILES table"))?;
    Ok(body
        .lines()
        .filter_map(|line| line.trim().strip_prefix('"'))
        .filter_map(|line| line.split_once('"').map(|(path, _)| path.to_owned()))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str, sha256: &str, embedded: bool) -> FileEntry {
        FileEntry {
            path: path.to_owned(),
            source: path.to_owned(),
            sha256: sha256.to_owned(),
            embedded,
        }
    }

    fn manifest(files: Vec<FileEntry>) -> Manifest {
        Manifest {
            schema_version: 1,
            tcl_patchlevel: "9.0.4".to_owned(),
            source_url: "https://example.invalid/tcl".to_owned(),
            source_revision: "0123456789abcdef0123456789abcdef01234567".to_owned(),
            revision: None,
            files,
        }
    }

    #[test]
    fn the_revision_moves_with_every_embedded_file_and_no_other() {
        let base = embedded_revision(&manifest(vec![
            entry("b.tcl", "bb", true),
            entry("a.tcl", "aa", true),
            entry("license.terms", "ll", false),
        ]));
        assert!(base.starts_with("9.0.4+0123456789ab."), "{base}");
        assert_eq!(base.len(), "9.0.4+0123456789ab.".len() + 12);

        // Listing order, and what is not embedded, do not matter.
        assert_eq!(
            base,
            embedded_revision(&manifest(vec![
                entry("license.terms", "changed", false),
                entry("a.tcl", "aa", true),
                entry("b.tcl", "bb", true),
            ]))
        );
        // A file that changes, goes or arrives does.
        for changed in [
            vec![entry("b.tcl", "bX", true), entry("a.tcl", "aa", true)],
            vec![entry("a.tcl", "aa", true)],
            vec![
                entry("b.tcl", "bb", true),
                entry("a.tcl", "aa", true),
                entry("c.tcl", "cc", true),
            ],
        ] {
            assert_ne!(base, embedded_revision(&manifest(changed)));
        }
    }

    #[test]
    fn parses_only_the_files_table_literals() {
        let source = "static FILES: X = embed![\n  \"init.tcl\",\n  \"x/pkgIndex.tcl\",\n];";
        assert_eq!(
            embedded_owner_files(source).expect("table"),
            BTreeSet::from(["init.tcl".to_owned(), "x/pkgIndex.tcl".to_owned()])
        );
    }
}
