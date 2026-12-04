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

//! Editor registrations for `SpecTcl` extensions and external pack sources.

use std::path::{Path, PathBuf};

use ls_types::{
    DidChangeWatchedFilesRegistrationOptions, FileOperationFilter, FileOperationPattern,
    FileOperationPatternOptions, FileOperationRegistrationOptions, FileSystemWatcher, GlobPattern,
    MessageType, OneOf, Registration, RelativePattern, Unregistration, Uri, WatchKind,
};
use tcl_lsp_session::client_sink::{ClientSink, bounded_client_request};
use tcl_lsp_session::pack_state::PackState;
use tcl_spectcl::{DiscoveryOptions, PackSet};

/// Reconcile editor watches and rename filters with the installed pack
/// extensions. Returns whether the extension set changed so the caller can
/// refresh the workspace index when needed.
pub async fn refresh_pack_extension_registrations(
    packs: &PackState<PackSet>,
    client: &dyn ClientSink,
) -> bool {
    const WATCH_ID: &str = "tcl-lsp-pack-extension-files";
    const WATCH_METHOD: &str = "workspace/didChangeWatchedFiles";
    const WILL_RENAME_ID: &str = "tcl-lsp-pack-extension-will-rename";
    const WILL_RENAME_METHOD: &str = "workspace/willRenameFiles";
    const DID_RENAME_ID: &str = "tcl-lsp-pack-extension-did-rename";
    const DID_RENAME_METHOD: &str = "workspace/didRenameFiles";

    let extensions = tcl_registry::dialects::pack_source_extensions();
    let watch_globs =
        tcl_registry::dialects::extension_globs_any_case(extensions.iter().map(String::as_str));
    let had_registrations = {
        let mut current = packs.source_extensions.lock().await;
        if *current == extensions {
            return false;
        }
        let had = !current.is_empty();
        current.clone_from(&extensions);
        had
    };

    // Unregister before registering: the ids are stable, and a client
    // still holding the previous set would otherwise match both — which
    // for a *retired* extension means events keep arriving for files the
    // server no longer considers source.
    if had_registrations {
        for (id, method) in [
            (WATCH_ID, WATCH_METHOD),
            (WILL_RENAME_ID, WILL_RENAME_METHOD),
            (DID_RENAME_ID, DID_RENAME_METHOD),
        ] {
            let _ = bounded_client_request(client.unregister_capability(vec![Unregistration {
                id: id.to_owned(),
                method: method.to_owned(),
            }]))
            .await;
        }
    }

    let watch_globs = match watch_globs {
        Ok(patterns) => patterns,
        Err(reason) => {
            client
                .log_message(
                    MessageType::WARNING,
                    format!(
                        "pack extensions cannot be represented as exact editor globs: {reason:?}"
                    ),
                )
                .await;
            // The source-extension identity changed even though client glob
            // registration was refused. Keep the independent index rescan.
            return true;
        }
    };

    if watch_globs.is_empty() {
        // Every pack extension retired; this is distinct from rendering refusal.
        return true;
    }

    let all_kinds = Some(WatchKind::Create | WatchKind::Change | WatchKind::Delete);
    let mut registrations = vec![Registration {
        id: WATCH_ID.to_owned(),
        method: WATCH_METHOD.to_owned(),
        register_options: serde_json::to_value(DidChangeWatchedFilesRegistrationOptions {
            watchers: watch_globs
                .iter()
                .map(|watch_glob| FileSystemWatcher {
                    // Case-folded per character for the same reason the static
                    // watcher is: watcher registrations carry no
                    // `ignoreCase` option and a client matches them
                    // case-sensitively on Linux.
                    glob_pattern: GlobPattern::String(watch_glob.clone()),
                    kind: all_kinds,
                })
                .collect(),
        })
        .ok(),
    }];

    // Rename filters use the same literal target encoding as watchers;
    // ignoreCase remains the protocol option independently of that encoding.
    let rename_options = FileOperationRegistrationOptions {
        filters: watch_globs
            .iter()
            .map(|glob| FileOperationFilter {
                scheme: Some("file".to_owned()),
                pattern: FileOperationPattern {
                    glob: glob.clone(),
                    // `None`, exactly as the static filter leaves it: the glob
                    // ends in an extension, so a directory cannot match it and
                    // naming a kind would only be a second way to say so.
                    matches: None,
                    options: Some(FileOperationPatternOptions {
                        ignore_case: Some(true),
                    }),
                },
            })
            .collect(),
    };
    for (id, method) in [
        (WILL_RENAME_ID, WILL_RENAME_METHOD),
        (DID_RENAME_ID, DID_RENAME_METHOD),
    ] {
        registrations.push(Registration {
            id: id.to_owned(),
            method: method.to_owned(),
            register_options: serde_json::to_value(&rename_options).ok(),
        });
    }

    if let Err(err) = bounded_client_request(client.register_capability(registrations)).await {
        // Same contract as every other dynamic registration here: a client
        // that cannot honour one declines it, and the server keeps working
        // with whatever the startup scan seeded.
        client
            .log_message(
                MessageType::LOG,
                format!("pack-extension registration declined by client: {err}"),
            )
            .await;
    }
    true
}

/// Reconcile external pack watches with the current discovery options.
/// The host supplies its relative-pattern capability and canonical path
/// projection. Capability is read after the old registration is retired.
pub async fn refresh_external_pack_watchers(
    packs: &PackState<PackSet>,
    client: &dyn ClientSink,
    options: &DiscoveryOptions,
    supports_relative_patterns: impl FnOnce() -> bool,
    watcher_for_base: fn(&Path, &str) -> Option<FileSystemWatcher>,
) {
    const REGISTRATION_ID: &str = "tcl-lsp-external-spec-packs";
    const METHOD: &str = "workspace/didChangeWatchedFiles";

    let mut roots: Vec<PathBuf> = Vec::new();
    if !options.skip_user_tier {
        roots.push(
            options
                .user_dir
                .clone()
                .unwrap_or_else(tcl_spectcl::discovery::user_dir),
        );
    }
    // Absolute settings entries only: a relative one resolves inside a
    // workspace folder, which the main registration already covers.
    let configured_absolute = options
        .configured
        .iter()
        .map(|path| (None, path))
        .chain(
            options
                .folder_configured
                .iter()
                .flat_map(|(folder, paths)| paths.iter().map(move |p| (Some(folder), p))),
        )
        .filter(|(_, path)| path.is_absolute())
        .map(|(_, path)| path.clone());
    roots.extend(configured_absolute);

    // Anything inside a workspace folder is already watched; registering it
    // again would only make the client send every event twice.
    let inside_workspace = |path: &Path| {
        options
            .workspace_roots
            .iter()
            .any(|root| path.starts_with(root))
    };
    // Each watch is a base directory plus a pattern under it, because
    // that is the only shape a client can honour for a directory outside
    // the workspace (`RelativePattern`, LSP 3.17). The joined spelling is
    // still what the change-detection below compares.
    let mut watches: Vec<(PathBuf, String)> = roots
        .iter()
        .filter(|path| !inside_workspace(path))
        .filter_map(|path| {
            // A settings entry may name one file or a directory to scan;
            // discovery accepts both, so the watch has to cover both.
            if tcl_spectcl::discovery::is_pack_file(path) {
                let parent = path.parent()?;
                let name = path.file_name()?.to_str()?;
                Some((parent.to_path_buf(), name.to_owned()))
            } else {
                Some((path.clone(), "**/*.tclspec".to_owned()))
            }
        })
        .collect();
    watches.sort();
    watches.dedup();
    let mut globs: Vec<String> = watches
        .iter()
        .filter_map(|(base, pattern)| {
            Some(format!(
                "{}/{pattern}",
                base.to_str()?.trim_end_matches('/')
            ))
        })
        .collect();
    globs.sort();
    globs.dedup();

    {
        let mut current = packs.external_watch_globs.lock().await;
        if *current == globs {
            return;
        }
        // Unregister before registering: the id is the same, and a client
        // that already holds it would otherwise be left with both sets.
        if !current.is_empty() {
            let _ = bounded_client_request(client.unregister_capability(vec![Unregistration {
                id: REGISTRATION_ID.to_owned(),
                method: METHOD.to_owned(),
            }]))
            .await;
        }
        current.clone_from(&globs);
    }
    if globs.is_empty() {
        return;
    }
    // Without `relativePatternSupport` there is no spelling for "watch
    // this directory outside the workspace": a bare absolute pattern is
    // matched against the workspace instead, which costs such a client
    // one watch descriptor per project directory rather than declining.
    // The packs are still discovered and loaded at startup; only the live
    // reload on an external edit is lost, which is what a client that
    // declines the registration gets anyway.
    if !supports_relative_patterns() {
        client
            .log_message(
                MessageType::LOG,
                format!(
                    "external spec-pack watchers not registered: client has no \
                     workspace.didChangeWatchedFiles.relativePatternSupport ({} root(s))",
                    globs.len()
                ),
            )
            .await;
        return;
    }

    let registration = Registration {
        id: REGISTRATION_ID.to_owned(),
        method: METHOD.to_owned(),
        register_options: serde_json::to_value(DidChangeWatchedFilesRegistrationOptions {
            watchers: watches
                .iter()
                .filter_map(|(base, pattern)| watcher_for_base(base, pattern))
                .collect(),
        })
        .ok(),
    };
    if let Err(err) = bounded_client_request(client.register_capability(vec![registration])).await {
        client
            .log_message(
                MessageType::LOG,
                format!("external spec-pack watcher registration declined by client: {err}"),
            )
            .await;
    }
}

/// Assemble the external watch for an admitted canonical base URI.
#[must_use]
pub fn relative_pack_file_watcher(base_uri: Uri, pattern: &str) -> FileSystemWatcher {
    FileSystemWatcher {
        glob_pattern: GlobPattern::Relative(RelativePattern {
            base_uri: OneOf::Right(base_uri),
            pattern: pattern.to_owned(),
        }),
        kind: Some(WatchKind::Create | WatchKind::Change | WatchKind::Delete),
    }
}
