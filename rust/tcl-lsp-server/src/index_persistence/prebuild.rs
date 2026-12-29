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

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::{CacheSource, LibrarySource, library_cache_path, library_root};
use crate::vfs::{NativeStore, SourceStore};
use tcl_lsp_core::workspace_index::persistence::{self, DropGeneration, IndexCache, RestoreIndex};

type BuildError = Box<dyn std::error::Error + Send + Sync>;
const BATCH_SIZE: usize = 64;

/// Prebuild the same per-library facts the language server loads on demand.
///
/// # Errors
///
/// Returns invalid input, analysis, or storage failures to the CLI.
pub fn build_library_indexes(
    directories: &[PathBuf],
    dialect: Option<&str>,
) -> Result<(), BuildError> {
    if persistence::disabled() {
        return Err("indexing is disabled by TCL_LSP_INDEX_CACHE_DISABLE".into());
    }
    if directories.is_empty() {
        return Err("provide at least one library directory".into());
    }
    let generation = DropGeneration::capture()?;
    let store = NativeStore;
    let mut libraries = BTreeMap::<_, BTreeSet<_>>::new();
    for dir in directories {
        let root = store.canonicalize(dir).map_err(|error| {
            std::io::Error::new(error.kind(), format!("{}: {error}", dir.display()))
        })?;
        store.read_dir(&root).map_err(|error| {
            std::io::Error::new(error.kind(), format!("{}: {error}", root.display()))
        })?;
        let mut files = Vec::new();
        crate::collect_tcl_files(&store, &root, usize::MAX, &mut files);
        println!("{}: found {} Tcl source files", root.display(), files.len());
        for path in files {
            if let Some(library) =
                library_root(&store, &path).or_else(|| path.parent().map(Path::to_path_buf))
            {
                libraries.entry(library).or_default().insert(path);
            }
        }
    }
    let inputs = analysis_inputs(&store, dialect)?;
    let mut failed = false;
    for (root, files) in libraries {
        if let Err(error) = build_library(&store, &root, files, &inputs, generation) {
            eprintln!("{}: {error}", root.display());
            failed = true;
        }
    }
    if failed {
        return Err("one or more library indexes could not be completed".into());
    }
    Ok(())
}

fn analysis_inputs(
    store: &dyn SourceStore,
    dialect: Option<&str>,
) -> Result<crate::ScanAnalysisInputs, BuildError> {
    let config = crate::read_ini_layer(
        store,
        crate::core_tcl_install::user_config_path(),
        crate::config_ini::Layer::Global,
    );
    let options = tcl_spectcl::DiscoveryOptions {
        configured: config
            .get("specPacks")
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(serde_json::Value::as_str)
            .map(PathBuf::from)
            .collect(),
        ..Default::default()
    };
    let files = tcl_spectcl::discovery::discover_in(store, &options);
    let packs = Arc::new(tcl_spectcl::bundled::load_discovered_in(
        store,
        &files,
        options.workspace_trust,
    ));
    tcl_spectcl::hooks::publish(&packs);
    tcl_spectcl::bundled::set_active(Some(Arc::clone(&packs)));
    tcl_spectcl::install::register_overlay(Arc::clone(&packs));

    let config = crate::parse_folder_config(&config).unwrap_or_default();
    let default_dialect = dialect
        .or(config.dialect.as_deref())
        .unwrap_or(crate::DEFAULT_SESSION_DIALECT);
    if !crate::is_known_dialect_name(default_dialect) {
        return Err(format!("unknown Tcl dialect {default_dialect:?}").into());
    }
    let bigip_version = match config.bigip_version {
        crate::BigipVersionSetting::Present(version) => version,
        crate::BigipVersionSetting::Absent => None,
    };
    Ok(crate::ScanAnalysisInputs {
        folder_dialects: Vec::new(),
        default_dialect: default_dialect.to_owned(),
        pack_key: packs.key,
        resource: crate::ResourceAnalyserInputs {
            package_provides: config.package_provides.unwrap_or_default(),
            bigip_version,
            declared_targets: config.declared_targets.unwrap_or_default(),
            source_encoding: None,
        },
        folder_resources: Vec::new(),
    })
}

fn build_library(
    store: &dyn SourceStore,
    root: &Path,
    files: BTreeSet<PathBuf>,
    inputs: &crate::ScanAnalysisInputs,
    generation: DropGeneration,
) -> Result<(), BuildError> {
    let started = std::time::Instant::now();
    let database = library_cache_path(store, root).ok_or("cannot identify the library cache")?;
    let producer = CacheSource::Library(root.to_path_buf()).producer();
    let (cache, recovery) = {
        let _fence = generation
            .begin_write()?
            .ok_or("index was cleared during the build")?;
        IndexCache::open_recovering_with_producer(&database, Some(&producer))?
    };
    println!("{} -> {}", root.display(), database.display());
    if let Some(recovery) = recovery {
        eprintln!("Using a recovery database after {recovery}");
    }
    let mut entries = BTreeMap::new();
    let mut restored = 0;
    let mut rebuilt = 0;
    let mut failed = false;
    for path in files {
        let result = build_file(store, &cache, root, &path, inputs);
        match result {
            Ok(Some((key, entry))) => {
                entries.insert(key, entry);
                rebuilt += 1;
            }
            Ok(None) => restored += 1,
            Err(error) => {
                eprintln!("  {}: {error}", path.display());
                failed = true;
            }
        }
        if entries.len() == BATCH_SIZE {
            commit_entries(&cache, &entries, generation)?;
            entries.clear();
        }
    }
    commit_entries(&cache, &entries, generation)?;
    let _fence = generation
        .begin_write()?
        .ok_or("index was cleared during the build")?;
    let removed = cache.missing_library_rows(root, || true)?;
    if !removed.is_empty()
        && !cache.try_write_idle(
            &BTreeMap::new(),
            persistence::IdleWrite {
                inventory: None,
                removed: Some(&removed),
                replace: false,
                context: None,
            },
            || true,
        )?
    {
        return Err("index was cleared during the build".into());
    }
    println!("  Restored {restored}, rebuilt {rebuilt}");
    if let Ok(reader) = persistence::IndexReader::open(&database) {
        let rebuild_ms = if rebuilt != 0 && restored == 0 {
            super::elapsed_ms(started.elapsed())
        } else {
            0
        };
        let _ = reader.record_activity(restored != 0, rebuild_ms);
    }
    if failed {
        return Err("some source files could not be indexed".into());
    }
    Ok(())
}

fn build_file(
    store: &dyn SourceStore,
    cache: &IndexCache,
    root: &Path,
    path: &Path,
    inputs: &crate::ScanAnalysisInputs,
) -> Result<Option<(String, persistence::Entry)>, BuildError> {
    let key = path
        .strip_prefix(root)?
        .to_str()
        .ok_or("path is not UTF-8")?;
    let uri = crate::canonical_file_uri(path).ok_or("cannot create a file URI")?;
    let bytes = store.read(path)?;
    let (raw, _) = store.decode_source(&bytes);
    let text = tcl_lexer::normalise_lone_cr(&raw);
    let dialect = crate::Backend::dialect_for_closed_sync(
        &uri,
        &text,
        None,
        &inputs.folder_dialects,
        &inputs.default_dialect,
    );
    let source = LibrarySource {
        path,
        uri,
        text: &text,
        dialect: &dialect,
        source_hash: persistence::digest(&bytes),
    };
    let context = source.context(inputs);
    match cache.restore(
        key,
        source.uri.as_str(),
        &text,
        source.source_hash,
        context,
        store,
    ) {
        Ok(_) => {
            println!("  {key} [{dialect}]: restored");
            Ok(None)
        }
        Err(reason) => {
            println!("  {key} [{dialect}]: rebuilding ({reason:?})");
            let entry = source
                .fact(store, inputs, context)
                .encode()
                .ok_or("facts exceed the cache format limits")?;
            Ok(Some((key.to_owned(), entry)))
        }
    }
}

fn commit_entries(
    cache: &IndexCache,
    entries: &BTreeMap<String, persistence::Entry>,
    generation: DropGeneration,
) -> Result<(), BuildError> {
    if entries.is_empty() {
        return Ok(());
    }
    let _fence = generation
        .begin_write()?
        .ok_or("index was cleared during the build")?;
    if !cache.write_scan(entries, None, false, None, || true)? {
        return Err("index was cleared during the build".into());
    }
    Ok(())
}
