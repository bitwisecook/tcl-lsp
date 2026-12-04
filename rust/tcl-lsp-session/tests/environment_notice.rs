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

//! Public behaviour of the tool-environment notice.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::task::{Context, Waker};

use ls_types::{
    ConfigurationItem, Diagnostic, MessageActionItem, MessageType, Registration,
    ShowDocumentParams, Unregistration, Uri, WorkspaceEdit,
};
use serde_json::Value;
use tcl_dialect::model::{EnvironmentDefinition, EnvironmentId, Provenance};
use tcl_lsp_session::client_sink::{ClientFuture, ClientResult, ClientSink, Refresh};
use tcl_lsp_session::environment_notice::EnvironmentNotice;
use tcl_lsp_session::vfs::NativeStore;

const TOOL_SHELLS: [&str; 6] = [
    "cadence-eda-tcl",
    "intel-quartus-eda-tcl",
    "mentor-eda-tcl",
    "microchip-libero-eda-tcl",
    "synopsys-eda-tcl",
    "xilinx-eda-tcl",
];

#[derive(Default)]
struct RecordingClient {
    dismiss: bool,
    messages: Mutex<Vec<String>>,
    logs: Mutex<Vec<(MessageType, String)>>,
}

impl RecordingClient {
    fn dismissing() -> Arc<Self> {
        Arc::new(Self {
            dismiss: true,
            ..Self::default()
        })
    }

    fn take_messages(&self) -> Vec<String> {
        std::mem::take(&mut *self.messages.lock().unwrap())
    }

    fn take_logs(&self) -> Vec<(MessageType, String)> {
        std::mem::take(&mut *self.logs.lock().unwrap())
    }
}

impl ClientSink for RecordingClient {
    fn publish_diagnostics(
        &self,
        _uri: Uri,
        _diagnostics: Vec<Diagnostic>,
        _version: Option<i32>,
    ) -> ClientFuture<'_, ()> {
        unreachable!("the notice does not publish diagnostics")
    }

    fn log_message(&self, level: MessageType, text: String) -> ClientFuture<'_, ()> {
        Box::pin(async move { self.logs.lock().unwrap().push((level, text)) })
    }

    fn show_message(&self, level: MessageType, text: String) -> ClientFuture<'_, ()> {
        Box::pin(async move {
            assert!(!self.dismiss, "expected a request with notice actions");
            assert_eq!(level, MessageType::INFO);
            self.messages.lock().unwrap().push(text);
        })
    }

    fn spec_packs_reloaded(
        &self,
        _changed: bool,
        _pack_file_extensions: Vec<Value>,
    ) -> ClientFuture<'_, ()> {
        unreachable!("the notice does not reload packs")
    }

    fn refresh(&self, _kind: Refresh) -> ClientFuture<'_, ClientResult<()>> {
        unreachable!("the notice does not request a refresh")
    }

    fn configuration(
        &self,
        _items: Vec<ConfigurationItem>,
    ) -> ClientFuture<'_, ClientResult<Vec<Value>>> {
        unreachable!("the notice waits for configuration applied by the server")
    }

    fn register_capability(&self, _items: Vec<Registration>) -> ClientFuture<'_, ClientResult<()>> {
        unreachable!("the notice does not register capabilities")
    }

    fn unregister_capability(
        &self,
        _items: Vec<Unregistration>,
    ) -> ClientFuture<'_, ClientResult<()>> {
        unreachable!("the notice does not unregister capabilities")
    }

    fn show_message_request(
        &self,
        level: MessageType,
        text: String,
        actions: Option<Vec<MessageActionItem>>,
    ) -> ClientFuture<'_, ClientResult<Option<MessageActionItem>>> {
        Box::pin(async move {
            assert!(self.dismiss, "expected a plain message");
            assert_eq!(level, MessageType::INFO);
            self.messages.lock().unwrap().push(text);
            let dismissal = actions
                .expect("notice actions")
                .into_iter()
                .find(|action| action.title == "Don't show again")
                .expect("a permanent dismissal action");
            Ok(Some(dismissal))
        })
    }

    fn show_document(&self, _params: ShowDocumentParams) -> ClientFuture<'_, ClientResult<bool>> {
        unreachable!("no Learn more action was chosen")
    }

    fn apply_edit(&self, _edit: WorkspaceEdit) -> ClientFuture<'_, ClientResult<bool>> {
        unreachable!("the notice does not request an edit")
    }
}

fn environment(name: &str) -> Arc<EnvironmentDefinition> {
    tcl_registry::model::resolve_known_environment(name)
        .unwrap_or_else(|| panic!("`{name}` names an environment"))
        .definition
}

fn settled_notice(state: Option<&Path>, actions: bool) -> Arc<EnvironmentNotice> {
    let notice = Arc::new(EnvironmentNotice::load(
        &NativeStore,
        state.map(Path::to_path_buf),
    ));
    notice.set_client_capabilities(actions, false);
    notice.mark_config_settled();
    notice
}

async fn offer(
    notice: &Arc<EnvironmentNotice>,
    client: &Arc<RecordingClient>,
    definition: Arc<EnvironmentDefinition>,
) {
    notice.clone().offer(client.clone(), definition).await;
}

fn marker_names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .expect("list the marker directory")
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort_unstable();
    names
}

#[tokio::test]
async fn synopsys_message_names_its_release_and_every_ambient_package() {
    let notice = settled_notice(None, false);
    let client = Arc::new(RecordingClient::default());
    offer(&notice, &client, environment("synopsys-eda-tcl")).await;
    assert_eq!(
        client.take_messages(),
        [
            "Synopsys DC / PrimeTime / ICC2 / Formality (synopsys-eda-tcl) is Tcl 8.6 plus the \
         synopsys-dc, synopsys-pt, synopsys-icc2, synopsys-fm, synopsys, sdc and upf packages. \
         Tool support is a set of library packages on a Tcl release, not a separate dialect; \
         your selection keeps working as before."
        ]
    );
}

#[tokio::test]
async fn the_message_lists_only_the_packages_in_the_definition() {
    let client = Arc::new(RecordingClient::default());
    for (count, expected) in [
        (0, "is Tcl 8.5. Tool support"),
        (1, "is Tcl 8.5 plus the vivado package. "),
        (2, "is Tcl 8.5 plus the vivado and sdc packages. "),
    ] {
        let mut definition = (*environment("xilinx-eda-tcl")).clone();
        definition.expected_packages.truncate(count);
        offer(&settled_notice(None, false), &client, Arc::new(definition)).await;
        let messages = client.take_messages();
        assert_eq!(messages.len(), 1);
        assert!(messages[0].contains(expected), "{messages:?}");
    }
}

#[tokio::test]
async fn notices_and_descriptions_use_the_same_release_and_packages() {
    let notice = settled_notice(None, false);
    let client = Arc::new(RecordingClient::default());
    for id in TOOL_SHELLS {
        let definition = environment(id);
        let release = definition.core_label().expect("a tool shell has a core");
        let packages: Vec<&str> = definition.ambient_packages().collect();
        let (last, init) = packages.split_last().expect("at least one package");
        let expected = format!(
            "{} ({id}) is {release} plus the {} and {last} packages.",
            definition.display_name,
            init.join(", ")
        );
        offer(&notice, &client, definition.clone()).await;
        let messages = client.take_messages();
        assert_eq!(messages.len(), 1);
        assert!(messages[0].starts_with(&expected), "{messages:?}");
        assert_eq!(
            definition.description(),
            format!(
                "{} — {release} + {}",
                definition.display_name,
                packages.join(", ")
            ),
            "{id}"
        );
    }
}

#[test]
fn only_the_six_bundled_tool_shells_are_offered() {
    let notice = EnvironmentNotice::load(&NativeStore, None);
    let mut qualifying: Vec<String> = tcl_registry::model::selectable_environments()
        .iter()
        .filter(|definition| notice.wants(definition))
        .map(|definition| definition.id.as_str().to_owned())
        .collect();
    qualifying.sort_unstable();
    assert_eq!(qualifying, TOOL_SHELLS);
    for name in ["tk", "tcl8.6", "jim", "f5-irules", "bpf", "expect"] {
        assert!(!notice.wants(&environment(name)), "{name}");
    }
    let mut own = (*environment("xilinx-eda-tcl")).clone();
    for provenance in [
        Provenance::BuiltIn,
        Provenance::User,
        Provenance::WorkspaceTrusted,
        Provenance::WorkspaceUntrusted,
    ] {
        own.provenance = provenance;
        assert!(!notice.wants(&own), "{provenance:?}");
    }
}

#[tokio::test]
async fn a_dismissal_creates_one_empty_marker_and_survives_restart() {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("state").join("notices");
    let markers = state.join("environment-kind");
    let notice = settled_notice(Some(&state), true);
    let client = RecordingClient::dismissing();
    let vivado = environment("xilinx-eda-tcl");
    assert!(notice.take_load_warning().is_none());
    assert!(notice.wants(&vivado));

    offer(&notice, &client, vivado.clone()).await;
    assert_eq!(client.take_logs(), [] as [(MessageType, String); 0]);
    assert_eq!(marker_names(&markers), ["xilinx-eda-tcl"]);
    let metadata = std::fs::metadata(markers.join("xilinx-eda-tcl")).unwrap();
    assert!(metadata.is_file());
    assert_eq!(metadata.len(), 0);

    let reloaded = settled_notice(Some(&state), false);
    assert!(reloaded.take_load_warning().is_none());
    assert!(!reloaded.wants(&vivado));
    assert!(reloaded.wants(&environment("synopsys-eda-tcl")));
}

#[tokio::test]
async fn a_second_session_can_dismiss_when_the_marker_already_exists() {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path();
    let markers = state.join("environment-kind");
    let previous_session = settled_notice(Some(state), true);
    let second_session = settled_notice(Some(state), true);
    let client = RecordingClient::dismissing();
    let vivado = environment("xilinx-eda-tcl");

    offer(&previous_session, &client, vivado.clone()).await;
    let marker = markers.join("xilinx-eda-tcl");
    std::fs::write(&marker, "existing contents").unwrap();
    offer(&second_session, &client, vivado).await;

    assert_eq!(client.take_messages().len(), 2);
    assert_eq!(client.take_logs(), [] as [(MessageType, String); 0]);
    assert_eq!(marker_names(&markers), ["xilinx-eda-tcl"]);
    assert_eq!(
        std::fs::read_to_string(&marker).unwrap(),
        "existing contents"
    );
}

#[tokio::test]
async fn simultaneous_dismissals_from_separate_sessions_all_stick() {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path();
    let markers = state.join("environment-kind");
    let client = RecordingClient::dismissing();
    let sessions: Vec<_> = TOOL_SHELLS
        .into_iter()
        .chain(TOOL_SHELLS)
        .map(|id| (settled_notice(Some(state), true), environment(id)))
        .collect();
    futures_util::future::join_all(
        sessions
            .iter()
            .map(|(notice, definition)| offer(notice, &client, definition.clone())),
    )
    .await;

    assert_eq!(client.take_messages().len(), sessions.len());
    assert_eq!(client.take_logs(), [] as [(MessageType, String); 0]);
    assert_eq!(marker_names(&markers), TOOL_SHELLS);
    let reloaded = settled_notice(Some(state), false);
    for id in TOOL_SHELLS {
        assert!(!reloaded.wants(&environment(id)), "{id}");
    }
}

#[tokio::test]
async fn an_id_that_is_not_a_plain_file_name_warns_without_writing_a_marker() {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path();
    let client = RecordingClient::dismissing();
    let notice = settled_notice(Some(state), true);
    for id in [
        "",
        ".hidden",
        "../escape",
        "a/b",
        r"a\b",
        "with space",
        "tcl:8.6",
    ] {
        let mut definition = (*environment("xilinx-eda-tcl")).clone();
        definition.id = EnvironmentId::new(id);
        offer(&notice, &client, Arc::new(definition)).await;
        let logs = client.take_logs();
        assert_eq!(logs.len(), 1, "{id:?}: {logs:?}");
        let (level, warning) = &logs[0];
        assert_eq!(*level, MessageType::WARNING);
        assert!(warning.contains(&format!("`{id}` is not usable as a marker file name")));
    }
    assert!(std::fs::read_dir(state).unwrap().next().is_none());
}

#[test]
fn only_files_in_the_marker_directory_are_dismissals() {
    let dir = tempfile::tempdir().unwrap();
    let markers = dir.path().join("environment-kind");
    std::fs::create_dir_all(markers.join("mentor-eda-tcl")).expect("create a directory");
    std::fs::write(markers.join("xilinx-eda-tcl"), "").expect("write a marker");
    let notice = EnvironmentNotice::load(&NativeStore, Some(dir.path().to_path_buf()));
    assert!(notice.take_load_warning().is_none());
    assert!(!notice.wants(&environment("xilinx-eda-tcl")));
    assert!(notice.wants(&environment("mentor-eda-tcl")));
}

#[tokio::test]
async fn a_session_with_no_state_directory_dismisses_for_this_session() {
    let notice = settled_notice(None, true);
    let client = RecordingClient::dismissing();
    let vivado = environment("xilinx-eda-tcl");
    assert!(notice.take_load_warning().is_none());
    assert!(notice.wants(&vivado));

    offer(&notice, &client, vivado.clone()).await;
    assert_eq!(client.take_messages().len(), 1);
    assert_eq!(client.take_logs(), [] as [(MessageType, String); 0]);
    assert!(!notice.wants(&vivado));
    assert!(settled_notice(None, true).wants(&vivado));
}

#[tokio::test]
async fn each_environment_is_shown_at_most_once_per_session() {
    let notice = settled_notice(None, false);
    let client = Arc::new(RecordingClient::default());
    let vivado = environment("xilinx-eda-tcl");
    assert!(notice.wants(&vivado));

    // Two document opens can both ask for an offer before either task starts.
    tokio::join!(
        offer(&notice, &client, vivado.clone()),
        offer(&notice, &client, vivado.clone()),
    );
    assert_eq!(client.take_messages().len(), 1);
    assert!(!notice.wants(&vivado));

    offer(&notice, &client, environment("synopsys-eda-tcl")).await;
    assert_eq!(client.take_messages().len(), 1);
}

#[tokio::test]
async fn an_offer_waits_for_initial_configuration_and_honours_live_changes() {
    let notice = Arc::new(EnvironmentNotice::load(&NativeStore, None));
    let client = Arc::new(RecordingClient::default());
    let vivado = environment("xilinx-eda-tcl");
    assert!(notice.enabled());

    let mut pending = std::pin::pin!(offer(&notice, &client, vivado.clone()));
    let mut context = Context::from_waker(Waker::noop());
    assert!(pending.as_mut().poll(&mut context).is_pending());
    assert_eq!(client.take_messages(), [] as [String; 0]);

    notice.set_enabled(false);
    notice.mark_config_settled();
    pending.await;
    assert_eq!(client.take_messages(), [] as [String; 0]);
    assert!(notice.wants(&vivado));

    notice.set_enabled(true);
    offer(&notice, &client, vivado).await;
    assert_eq!(client.take_messages().len(), 1);
}
