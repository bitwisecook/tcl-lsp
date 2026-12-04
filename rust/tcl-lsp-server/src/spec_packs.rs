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

//! The workspace's `SpecTcl` packs: discovery, reload, the registrations they claim and the notices they publish.

use std::path::PathBuf;
use std::sync::Arc;

use tcl_registry::CommandRegistry;

use crate::{Backend, studio_source};

mod notices;
mod registrations;
mod reload;
mod reports;

pub(super) use notices::pack_notice_diagnostic;
#[cfg(test)]
pub(super) use notices::whole_line_range;

/// Which event asked for a `SpecTcl` pack reload.
///
/// The trigger distinguishes the **startup** reload from the others, which is what
/// [`STARTUP_RELOAD_HOLD_ENV`] needs: only the startup reload honours the
/// test-only hold that forces the two-reload interleaving this module is
/// careful about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReloadTrigger {
    /// The one `initialized` starts, which parses the bundled EDA loadables
    /// and is by far the slowest.
    Startup,
    /// A `.tclspec` appeared, changed, or was deleted.
    WatchedFile,
    /// An actual Studio session acquired, published or retired a source.
    StudioSource,
    /// `tclLsp.specPacks` may have moved, so the discovery inputs did.
    Config,
    /// The client reported a different Workspace Trust state, so a workspace
    /// pack's hook bodies start or stop running. The pack-set key mixes the
    /// state, so the reload re-installs even though no file moved.
    Trust,
}

/// The workspace's published pack set, stamped with the reload generation that
/// published it.
///
/// The stamp is what makes publish order a function of **when the disk was
/// read** rather than of who finished last: a reload takes its sequence number
/// before it looks at the filesystem, so a snapshot taken earlier carries a
/// smaller number no matter how long it then spends parsing. See
/// [`crate::BackendState::spec_pack_reload_seq`].
#[derive(Default)]
pub(super) struct PublishedPackSet {
    /// The sequence number of the reload that published `packs`; `0` before
    /// anything has been published.
    pub(super) seq: u64,
    pub(super) packs: Arc<tcl_spectcl::PackSet>,
}

#[derive(Clone, Copy)]
struct PackReloadSourceViews<'a> {
    loader_inputs: &'a tcl_spectcl::pack::LoadedSourceInputs,
    studio_snapshot: &'a studio_source::StudioSourceSnapshot,
    pub(super) overlays: &'a [(&'static tcl_dialect::DialectProfile, Arc<CommandRegistry>)],
    read: PackFilesRead<'a>,
}

/// The discovered pack files a load read, and the trust it read them under.
#[derive(Clone, Copy)]
struct PackFilesRead<'a> {
    files: &'a [tcl_spectcl::PackFile],
    workspace_trust: tcl_dialect::model::WorkspaceTrust,
}

/// What one pack load read and loaded: the pack set, the sources it read and
/// the discovered files it read them from.
struct LoadedPackConfiguration {
    loaded: tcl_spectcl::PackSet,
    studio_snapshot: studio_source::StudioSourceSnapshot,
    options: tcl_spectcl::DiscoveryOptions,
    configured_sources: Vec<Vec<PathBuf>>,
    loader_inputs: tcl_spectcl::pack::LoadedSourceInputs,
    files: Vec<tcl_spectcl::PackFile>,
}

/// A successfully settled pack generation and its actual discovery input.
pub(super) struct PackConfigurationPublication {
    pub(super) options: tcl_spectcl::DiscoveryOptions,
    pub(super) configured_sources: Vec<Vec<PathBuf>>,
    pub(super) seq: u64,
    pub(super) packs: Arc<tcl_spectcl::PackSet>,
    pub(super) studio_snapshot: studio_source::StudioSourceSnapshot,
    pub(super) loader_inputs: tcl_spectcl::pack::LoadedSourceInputs,
    pub(super) overlays: Vec<(&'static tcl_dialect::DialectProfile, Arc<CommandRegistry>)>,
}

impl PackConfigurationPublication {
    fn overlays_current(&self) -> bool {
        !self.overlays.is_empty()
            && self.overlays.iter().all(|(profile, installed)| {
                tcl_registry::model::ingress::resolve_environment(profile.name)
                    .context_registry(
                        &tcl_registry::model::KeyedVersions::default(),
                        self.packs.key,
                    )
                    .is_ok_and(|context| Arc::ptr_eq(context.commands(), installed))
            })
    }

    pub(super) fn matches_installed(
        &self,
        options: &tcl_spectcl::DiscoveryOptions,
        published: &PublishedPackSet,
    ) -> bool {
        options == &self.options
            && published.seq == self.seq
            && Arc::ptr_eq(&published.packs, &self.packs)
            && self.has_configured_contributions()
    }

    pub(super) fn has_configured_contributions(&self) -> bool {
        self.configured_sources.len() == self.options.configured.len()
            && self.packs.load_errors.is_empty()
            && self.configured_sources.iter().all(|sources| {
                !sources.is_empty()
                    && sources.iter().all(|source| {
                        self.packs
                            .packs
                            .iter()
                            .any(|pack| pack.files.contains(source))
                    })
            })
    }
}

impl Backend {
    /// The workspace's loaded `SpecTcl` packs.  Clones the `Arc` and drops the
    /// lock, so no request path holds it across an await.
    pub(super) async fn spec_packs(&self) -> Arc<tcl_spectcl::PackSet> {
        Arc::clone(&self.spec_packs.lock().await.packs)
    }
}
