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

//! The one-time explanation of what a tool environment is.
//!
//! The six EDA shells (Vivado, Quartus, Questa, Libero, Synopsys, Cadence) are
//! environments of kind [`EnvironmentKind::Packages`] shipped in a bundled
//! pack: a stock Tcl release with library packages loaded, not a separate
//! dialect. The first time a document resolves to one, the server tells the
//! user so, once per environment per session, and never again once the user
//! has asked not to be told.
//!
//! The server owns the message because it owns the environment catalogue, and
//! a server-sent message renders in every editor with no client code:
//! `window/showMessageRequest` with two actions when the client advertises
//! `window.showMessage.messageActionItem`, plain `window/showMessage`
//! otherwise. *Learn more* opens the KCS note (`window/showDocument`, or the
//! URL on the log channel when the client cannot show a document); *Don't
//! show again* is recorded as one empty marker file per environment under the
//! per-user state directory
//! ([`tcl_ide_workspace::tcl_install::user_notices_dir`]), so the choice follows
//! the user across editors. A marker is created, never rewritten, so two
//! servers recording different dismissals share no write.
//!
//! This is the one scoped exception to the silence `config-precedence.md`
//! keeps about ignored settings: it explains a classification rather than
//! reporting a setting that was overridden. `tclLsp.notifications.environmentKind`
//! (`[notifications] environment_kind` in `config.ini`) turns it off.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use ls_types::{MessageActionItem, MessageType, ShowDocumentParams, Uri};
use tcl_dialect::model::{EnvironmentDefinition, EnvironmentKind, Provenance};

use crate::client_sink::{ClientSink, bounded_client_request};
use crate::vfs::SourceStore;

/// The KCS note *Learn more* opens.
pub(crate) const LEARN_MORE_URL: &str = "https://github.com/bitwisecook/tcl-lsp/blob/rust/docs/kcs/features/kcs-feature-tool-environments.md";

/// The action that opens [`LEARN_MORE_URL`].
pub(crate) const LEARN_MORE: &str = "Learn more";

/// The action that records the dismissal.
pub(crate) const DONT_SHOW_AGAIN: &str = "Don't show again";

/// The subdirectory of the notices directory that holds this notice's markers:
/// one empty file per dismissed environment, named for its id.
const ENVIRONMENT_KIND_DIRECTORY: &str = "environment-kind";

/// How long a notice waits for the first configuration pull before it decides
/// whether the setting switches it off.
///
/// A document restored at start-up opens concurrently with `initialized`, whose
/// pull carries `notifications.environmentKind`; deciding before it lands would
/// show the notice to a user who has turned it off. The bound only matters for
/// a client that never answers the pull, and after it the notice decides on
/// the built-in default.
const CONFIG_SETTLE_WAIT: Duration = Duration::from_secs(30);

/// Whether a document resolved to `definition` earns the notice: a tool shell
/// (kind `Packages`) that ships in a bundled pack. `tk` is `Packages` but
/// built in, and a user- or workspace-pack environment is the user's own, so
/// neither has anything to be told.
pub(crate) fn qualifies(definition: &EnvironmentDefinition) -> bool {
    definition.kind == EnvironmentKind::Packages && definition.provenance == Provenance::BundledPack
}

/// The notice text for `definition`, built from the environment so the release
/// and the package list are the catalogue's, never copied:
///
/// `Xilinx Vivado (xilinx-eda-tcl) is Tcl 8.5 plus the vivado, sdc and upf
/// packages. Tool support is a set of library packages on a Tcl release, not a
/// separate dialect; your selection keeps working as before.`
///
/// The release and the ambient packages are
/// [`EnvironmentDefinition::core_label`] and
/// [`EnvironmentDefinition::ambient_packages`], the same two the description
/// every picker shows is made of.
pub(crate) fn notice_text(definition: &EnvironmentDefinition) -> String {
    let release = definition.core_label().unwrap_or_else(|| "Tcl".to_owned());
    let packages: Vec<&str> = definition.ambient_packages().collect();
    let plus = match packages.as_slice() {
        [] => String::new(),
        [only] => format!(" plus the {only} package"),
        [init @ .., last] => format!(" plus the {} and {last} packages", init.join(", ")),
    };
    format!(
        "{} ({}) is {release}{plus}. Tool support is a set of library packages on a Tcl \
         release, not a separate dialect; your selection keeps working as before.",
        definition.display_name,
        definition.id.as_str(),
    )
}

/// Ids the server has dismissed or shown, guarded by one lock so a claim reads
/// and writes both together.
#[derive(Debug)]
struct Seen {
    /// Dismissed by the user.
    dismissed: Vec<String>,
    /// Shown this session, whatever the reply.
    shown: Vec<String>,
}

/// The notice's session state: what has been dismissed or shown, the setting
/// that switches it off, and what the connected client can render.
///
/// Held in an `Arc` by the backend so the task that presents the notice owns
/// its state and never borrows the backend across an await on the client.
#[derive(Debug)]
pub(crate) struct EnvironmentNotice {
    /// The directory holding one marker file per dismissed environment; `None`
    /// when the platform has no home for it, in which case a dismissal lasts
    /// for the session only.
    markers: Option<PathBuf>,
    /// `tclLsp.notifications.environmentKind`.
    enabled: AtomicBool,
    /// The client advertised `window.showMessage.messageActionItem`.
    message_action_items: AtomicBool,
    /// The client advertised `window.showDocument.support`.
    show_document: AtomicBool,
    /// Flips to `true` once the first configuration pull has been applied.
    config_settled: tokio::sync::watch::Sender<bool>,
    /// A problem reading the marker directory at start-up, reported once.
    load_warning: Mutex<Option<String>>,
    seen: Mutex<Seen>,
}

impl EnvironmentNotice {
    /// State that records dismissals as markers in `markers`, starting from
    /// `dismissed`.
    fn new(markers: Option<PathBuf>, dismissed: Vec<String>) -> Self {
        Self {
            markers,
            enabled: AtomicBool::new(true),
            message_action_items: AtomicBool::new(false),
            show_document: AtomicBool::new(false),
            config_settled: tokio::sync::watch::channel(false).0,
            load_warning: Mutex::new(None),
            seen: Mutex::new(Seen {
                dismissed,
                shown: Vec::new(),
            }),
        }
    }

    /// State with nowhere to persist: dismissals last for the session.
    #[cfg(test)]
    pub(crate) fn in_memory() -> Self {
        Self::new(None, Vec::new())
    }

    /// Read the dismissals from the marker directory under `notices_dir` once,
    /// at start-up: each file in it is a dismissed environment id.
    ///
    /// A missing directory dismisses nothing. A directory that cannot be read
    /// (bad permissions, not a directory) also dismisses nothing and leaves
    /// one warning for [`Self::take_load_warning`]; the directory is never an
    /// error the session depends on.
    pub(crate) fn load(store: &dyn SourceStore, notices_dir: Option<PathBuf>) -> Self {
        let Some(markers) = notices_dir.map(|dir| dir.join(ENVIRONMENT_KIND_DIRECTORY)) else {
            return Self::new(None, Vec::new());
        };
        match store.read_dir(&markers) {
            Ok(entries) => {
                let mut dismissed: Vec<String> = entries
                    .iter()
                    .filter(|entry| !entry.is_dir)
                    .filter_map(|entry| entry.path.file_name()?.to_str().map(str::to_owned))
                    .collect();
                dismissed.sort();
                Self::new(Some(markers), dismissed)
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Self::new(Some(markers), Vec::new())
            }
            Err(error) => {
                let warning = format!(
                    "tcl-lsp: could not read {}: {error}; notices you dismissed may be shown again",
                    markers.display()
                );
                let notice = Self::new(Some(markers), Vec::new());
                *notice
                    .load_warning
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner) = Some(warning);
                notice
            }
        }
    }

    /// The warning [`Self::load`] left, handed out once.
    pub(crate) fn take_load_warning(&self) -> Option<String> {
        self.load_warning
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }

    /// Record what the client can render, from its `initialize` capabilities.
    pub(crate) fn set_client_capabilities(&self, message_action_items: bool, show_document: bool) {
        self.message_action_items
            .store(message_action_items, Ordering::Relaxed);
        self.show_document.store(show_document, Ordering::Relaxed);
    }

    /// Apply `tclLsp.notifications.environmentKind`.
    pub(crate) fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
    }

    /// Whether `tclLsp.notifications.environmentKind` allows the notice.
    pub(crate) fn enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    /// Release notices that were waiting on the first configuration pull.
    pub(crate) fn mark_config_settled(&self) {
        self.config_settled.send_replace(true);
    }

    /// Whether a document resolved to `definition` still needs the notice
    /// considered: it qualifies, and neither the user nor this session has
    /// dealt with it. The cheap check the open path makes before spawning.
    pub(crate) fn wants(&self, definition: &EnvironmentDefinition) -> bool {
        if !qualifies(definition) {
            return false;
        }
        let id = definition.id.as_str();
        let seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        !seen.dismissed.iter().any(|known| known == id)
            && !seen.shown.iter().any(|known| known == id)
    }

    /// Take the one showing this session is allowed for `id`. `false` when the
    /// user dismissed it, or another document already claimed it.
    fn claim(&self, id: &str) -> bool {
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        if seen.dismissed.iter().any(|known| known == id)
            || seen.shown.iter().any(|known| known == id)
        {
            return false;
        }
        seen.shown.push(id.to_owned());
        true
    }

    /// Wait for the first configuration pull, bounded by [`CONFIG_SETTLE_WAIT`].
    async fn wait_for_config(&self) {
        let mut settled = self.config_settled.subscribe();
        let _ = crate::rt::timeout(CONFIG_SETTLE_WAIT, settled.wait_for(|done| *done)).await;
    }

    /// Show the notice for `definition` if the setting allows it and this
    /// session has not shown it yet. Runs as its own task: it awaits the
    /// client, and nothing it holds is a document or analyser lock.
    pub(crate) async fn offer(
        self: Arc<Self>,
        client: Arc<dyn ClientSink>,
        definition: Arc<EnvironmentDefinition>,
    ) {
        self.wait_for_config().await;
        let id = definition.id.as_str();
        if !self.enabled() || !self.claim(id) {
            return;
        }
        let text = notice_text(&definition);
        if !self.message_action_items.load(Ordering::Relaxed) {
            client.show_message(MessageType::INFO, text).await;
            return;
        }
        let actions = [LEARN_MORE, DONT_SHOW_AGAIN]
            .into_iter()
            .map(|title| MessageActionItem {
                title: title.to_owned(),
                properties: std::collections::HashMap::new(),
            })
            .collect();
        let reply = client
            .show_message_request(MessageType::INFO, text, Some(actions))
            .await;
        match reply {
            Ok(Some(chosen)) if chosen.title == LEARN_MORE => {
                self.learn_more(client.as_ref()).await
            }
            Ok(Some(chosen)) if chosen.title == DONT_SHOW_AGAIN => {
                self.dismiss(client.as_ref(), id).await
            }
            _ => {}
        }
    }

    /// Open the KCS note: an external `window/showDocument` when the client can
    /// show one, otherwise (or when it declines) the URL on the log channel.
    async fn learn_more(&self, client: &dyn ClientSink) {
        if self.show_document.load(Ordering::Relaxed)
            && let Ok(uri) = LEARN_MORE_URL.parse::<Uri>()
        {
            let shown = bounded_client_request(client.show_document(ShowDocumentParams {
                uri,
                external: Some(true),
                take_focus: None,
                selection: None,
            }))
            .await;
            if matches!(shown, Ok(true)) {
                return;
            }
        }
        client
            .log_message(
                MessageType::INFO,
                format!("tcl-lsp: about tool environments: {LEARN_MORE_URL}"),
            )
            .await;
    }

    /// Record the dismissal in memory at once and on disk off the async
    /// thread; a failed write leaves one warning and the dismissal in force
    /// for the rest of the session.
    async fn dismiss(self: &Arc<Self>, client: &dyn ClientSink, id: &str) {
        {
            let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
            if !seen.dismissed.iter().any(|known| known == id) {
                seen.dismissed.push(id.to_owned());
            }
        }
        let notice = Arc::clone(self);
        let id = id.to_owned();
        let written = crate::rt::spawn_blocking(move || notice.persist(&id)).await;
        let failure = match written {
            Ok(Ok(())) => return,
            Ok(Err(error)) => error.to_string(),
            Err(error) => error.to_string(),
        };
        client
            .log_message(
                MessageType::WARNING,
                format!("tcl-lsp: could not save your choice: {failure}"),
            )
            .await;
    }

    /// Record the dismissal of `id` as a marker file in the marker directory.
    ///
    /// This writes with `std::fs` where the start-up read goes through the
    /// [`SourceStore`]: the store has no create-new write, and holds the files
    /// a host supplies rather than the user's state directory. The directory
    /// is `None` wherever the host has no such directory (off-native), so a
    /// write only ever reaches a real file system.
    fn persist(&self, id: &str) -> std::io::Result<()> {
        match self.markers.as_deref() {
            Some(markers) => record_dismissal(markers, id),
            None => Ok(()),
        }
    }
}

/// Create the marker for `id` in `markers`, creating the directory first.
///
/// The marker is created with create-new semantics and is never written to, so
/// recording a dismissal shares no write with any other server: two servers
/// dismissing different environments create different files, and two
/// dismissing the same one agree. A marker that already exists means the
/// environment is already dismissed, which is success.
fn record_dismissal(markers: &Path, id: &str) -> std::io::Result<()> {
    if !is_marker_name(id) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("`{id}` is not usable as a marker file name"),
        ));
    }
    std::fs::create_dir_all(markers)?;
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(markers.join(id))
    {
        Err(error) if error.kind() != std::io::ErrorKind::AlreadyExists => Err(error),
        _ => Ok(()),
    }
}

/// Whether `id` is safe to use as a file name in the marker directory: an
/// environment id is letters, digits and `-`, `_` or `.`, and never names a
/// hidden file or a path.
fn is_marker_name(id: &str) -> bool {
    !id.is_empty()
        && !id.starts_with('.')
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

#[cfg(test)]
mod tests;
