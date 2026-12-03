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

//! Generate the iRule-test framework's registry-backed Tcl data assets.
//!
//! The framework is intentionally Tcl so it can run in a stock `tclsh` as
//! well as the in-process VM, but its event and command surfaces belong to
//! `tcl-registry`.  This module projects those owners into the framework
//! assets that need them:
//!
//! - `rust/tcl-irule-test/tcl/_event_data.tcl` — event order, flow chains,
//!   and multiplicity sets from [`tcl_registry::events::EventRegistry`];
//! - `rust/tcl-irule-test/tcl/_mock_names.tcl` — exact authored simulator labels
//!   projected through the shared mock publication recipe;
//! - `rust/tcl-irule-test/tcl/_mock_stubs.tcl` — generic fallback mock actions
//!   for command specs without a hand-written Tcl mock;
//! - `rust/tcl-irule-test/tcl/_user_surface_data.tcl` — unavailable modern core
//!   commands, including individually callable qualified ensemble members.
//!
//! Run `cargo xtask gen-irule-test-data` to update the checked-in files, or
//! pass `--check` to make stale generated data fail the Rust check gate.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::process::ExitCode;

use anyhow::{Context, Result};
use tcl_registry::events::{EventRegistry, FlowChain, OrderEntry};
use tcl_registry::model::ResolvedContext;
use tcl_registry::simulator_mock_name::SimulatorMockName;
use tcl_registry::{CommandRegistry, RuntimeBacking};

use crate::util::{DISABLED_SENTINEL, license_banner, repo_root, write_if_changed};

const EVENT_DATA_PATH: &str = "rust/tcl-irule-test/tcl/_event_data.tcl";
const MOCK_NAMES_PATH: &str = "rust/tcl-irule-test/tcl/_mock_names.tcl";
const SIMULATION_ROSTER_PATH: &str = "rust/tcl-irule-test/tcl/_registry_data.tcl";
const MOCK_STUBS_PATH: &str = "rust/tcl-irule-test/tcl/_mock_stubs.tcl";
const USER_SURFACE_PATH: &str = "rust/tcl-irule-test/tcl/_user_surface_data.tcl";
const HAND_WRITTEN_MOCKS_PATH: &str = "rust/tcl-irule-test/tcl/command_mocks.tcl";
const GENERATED_BY: &str = "cargo xtask gen-irule-test-data";
/// The canonical id of the environment the iRules harness simulates — the
/// one dialect name this generator resolves through the ingress seam.
const IRULES_DIALECT: &str = "f5-irules";

/// A generic stub-table entry.  The key is exactly the tail returned by the
/// Tcl framework's `_mock_proc_name`; the values are the decision-log
/// category and action.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct MockStubEntry {
    mock_name: String,
    category: String,
    action: String,
}

fn tcl_list(words: &[&str]) -> String {
    if words.is_empty() {
        "{}".to_owned()
    } else {
        format!("{{{}}}", words.join(" "))
    }
}

fn render_event_data(order: &[OrderEntry], chains: &[FlowChain], events: &EventRegistry) -> String {
    let mut out = license_banner("#");
    let _ = write!(
        out,
        "# _event_data.tcl -- AUTO-GENERATED from tcl-registry by `{GENERATED_BY}`\n#\n# DO NOT EDIT. Regenerate with:\n#   {GENERATED_BY}\n#\n# Source owner: tcl-registry::events::EventRegistry.\n\n"
    );
    out.push_str("namespace eval ::orch {\n\n");
    out.push_str("    # Canonical event firing order: {event_name profile_gates}.\n");
    out.push_str("    variable MASTER_ORDER {\n");
    for entry in order {
        let _ = writeln!(
            out,
            "        {{{:<40} {}}}",
            entry.event,
            tcl_list(entry.profile_gates)
        );
    }
    out.push_str("    }\n\n");
    out.push_str("    variable _event_index\n    array set _event_index {}\n");
    out.push_str("    variable _idx 0\n    foreach _entry $MASTER_ORDER {\n");
    out.push_str("        set _event_index([lindex $_entry 0]) $_idx\n        incr _idx\n    }\n");
    out.push_str("    unset _idx _entry\n\n");

    let mut once: Vec<_> = events
        .all_event_names()
        .into_iter()
        .filter(|event| events.is_once_per_connection(event))
        .collect();
    once.sort_unstable();
    out.push_str("    # Events that fire at most once per connection.\n");
    out.push_str("    variable ONCE_PER_CONNECTION {\n");
    for event in once {
        let _ = writeln!(out, "        {event}");
    }
    out.push_str("    }\n\n");

    let mut per_request: Vec<_> = events
        .all_event_names()
        .into_iter()
        .filter(|event| events.is_per_request(event))
        .collect();
    per_request.sort_unstable();
    out.push_str("    # Events that fire once per request/transaction.\n");
    out.push_str("    variable PER_REQUEST {\n");
    for event in per_request {
        let _ = writeln!(out, "        {event}");
    }
    out.push_str("    }\n\n");

    out.push_str("    # Pre-built registry-owned flow chains.\n");
    out.push_str("    variable FLOW_CHAINS\n    array set FLOW_CHAINS {}\n\n");
    let mut chains: Vec<_> = chains.iter().collect();
    chains.sort_unstable_by_key(|chain| chain.chain_id);
    for chain in chains {
        let _ = writeln!(out, "    set FLOW_CHAINS({}) {{", chain.chain_id);
        let _ = writeln!(out, "        profiles {}", tcl_list(chain.profiles));
        out.push_str("        steps {\n");
        for step in &chain.steps {
            let _ = writeln!(out, "            {{{} {}}}", step.event, step.phase);
        }
        out.push_str("        }\n    }\n\n");
    }
    out.push_str("}\n");
    out
}

fn simulation_command_labels(source: &str) -> Result<BTreeSet<String>> {
    let config = tcl_lexer::LexerConfig::for_dialect("tcl8.4");
    let mut labels = BTreeSet::new();
    let mut found = BTreeSet::new();
    for command in tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config) {
        if command.name() != "namespace"
            || command.args().len() != 3
            || command.args()[..2] != ["eval", "::itest::cmd"]
        {
            continue;
        }
        anyhow::ensure!(
            !command.is_partial && command.arg_tokens()[2].kind == tcl_lexer::TokenType::Str,
            "simulation command roster requires an original braced namespace body"
        );
        for variable in tcl_source::segment::segment_commands_with_offset_and_config(
            &command.args()[2],
            0,
            config.nested(),
        ) {
            if variable.name() != "variable"
                || variable.args().len() != 2
                || !matches!(
                    variable.args()[0].as_str(),
                    "_gen_namespaced_commands" | "_gen_toplevel_commands"
                )
            {
                continue;
            }
            anyhow::ensure!(
                !variable.is_partial && variable.arg_tokens()[1].kind == tcl_lexer::TokenType::Str,
                "simulation command roster requires original braced command lists"
            );
            anyhow::ensure!(
                found.insert(variable.args()[0].clone()),
                "duplicate simulation command list"
            );
            labels.extend(
                tcl_syntax::list::split_list_in(&variable.args()[1], config.escapes)
                    .map_err(|error| anyhow::anyhow!("invalid simulation command list: {error:?}"))?
                    .into_iter()
                    .map(std::borrow::Cow::into_owned),
            );
        }
    }
    anyhow::ensure!(found.len() == 2, "missing simulation command roster");
    Ok(labels)
}

fn render_mock_names(labels: &BTreeSet<String>) -> String {
    let mut out = String::from(
        "# Authored simulator roster projection; regenerate with cargo xtask gen-irule-test-data.\nnamespace eval ::itest::cmd {\n    variable _mock_names\n    array set _mock_names {\n",
    );
    for label in labels {
        let Some(publication) = SimulatorMockName::for_label(label) else {
            continue;
        };
        let mock = publication.command_address();
        let _ = writeln!(
            out,
            "        {} {}",
            tcl_syntax::list::list_element(label),
            tcl_syntax::list::list_element(&mock)
        );
    }
    out.push_str("    }\n}\n");
    out
}

fn handwritten_mock_names(source: &str) -> BTreeSet<String> {
    source
        .lines()
        .filter_map(|line| line.strip_prefix("    proc "))
        .filter_map(|rest| rest.split_whitespace().next())
        .map(str::to_owned)
        .collect()
}

fn stub_entries(
    registry: &CommandRegistry,
    context: &ResolvedContext,
    handwritten: &BTreeSet<String>,
) -> Vec<MockStubEntry> {
    let mut entries = BTreeSet::new();
    for command in registry.command_names() {
        // Catalogue membership does not establish availability in this simulator.
        let Some(spec) = context.resolve_spec(registry.facts(), command) else {
            continue;
        };
        // A command the runtime already supplies — a shipped builtin, or a
        // Tcl body it carries — is not this harness's to mock: its declared
        // backing says the real thing runs, so a stub would only shadow it.
        // Only a command nothing executes, or one the host registers
        // natively, needs a mock.
        if !matches!(
            spec.runtime_backing,
            RuntimeBacking::None | RuntimeBacking::HostNative
        ) {
            continue;
        }
        if command == DISABLED_SENTINEL || command.starts_with("::tcl::mathop::") {
            continue;
        }
        let Some(publication) = SimulatorMockName::for_label(command) else {
            continue;
        };
        let mock_name = publication.suffix().to_owned();
        if handwritten.contains(&mock_name) {
            continue;
        }
        entries.insert(MockStubEntry {
            mock_name,
            category: publication.category().to_owned(),
            action: publication.action().to_owned(),
        });
    }
    entries.into_iter().collect()
}

fn render_mock_stubs(entries: &[MockStubEntry]) -> String {
    let mut out = license_banner("#");
    let _ = write!(
        out,
        "# _mock_stubs.tcl -- AUTO-GENERATED from tcl-registry by `{GENERATED_BY}`\n#\n# DO NOT EDIT. Regenerate with:\n#   {GENERATED_BY}\n#\n# The action table covers registry commands that do not have a hand-written\n# mock proc in command_mocks.tcl.\n\n"
    );
    out.push_str("namespace eval ::itest::cmd {\n\n");
    out.push_str("    # One generic fallback for registry-only commands.\n");
    out.push_str("    proc _stub {cat action args} {\n");
    out.push_str(
        "        ::itest::log_decision $cat $action $args\n        return \"\"\n    }\n\n",
    );
    out.push_str("    # Map: _mock_proc_name tail -> {decision category action}.\n");
    out.push_str("    variable _stub_actions\n    array set _stub_actions {\n");
    for entry in entries {
        let _ = writeln!(
            out,
            "    {} {{{} {}}}",
            entry.mock_name, entry.category, entry.action
        );
    }
    out.push_str("    }\n}\n\n");
    let _ = writeln!(out, "# Total stub actions generated: {}", entries.len());
    out
}

fn unavailable_modern_commands(
    registry: &CommandRegistry,
    context: &ResolvedContext,
) -> BTreeSet<String> {
    let tcl84 = crate::environment::context_for_dialect("tcl8.4");
    let modern_tcl =
        ["tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"].map(crate::environment::context_for_dialect);
    let mut commands: BTreeSet<_> = registry
        .command_descriptor_keys()
        .filter(|descriptor| {
            let command = descriptor.label();
            registry
                .specs(command)
                .iter()
                .any(|spec| tcl_registry::registry::spec_pack_of(spec) == Some("tcl"))
                && modern_tcl
                    .iter()
                    .any(|context| context.resolve_spec(registry.facts(), command).is_some())
                && tcl84.resolve_spec(registry.facts(), command).is_none()
                && context.resolve_spec(registry.facts(), command).is_none()
        })
        .map(tcl_registry::CanonicalCommandDescriptorKey::rooted_binding_label)
        .collect();
    // TclOO definition members have a native namespace roster rather than
    // ordinary callable catalogue rows. The same owner seeds source lookup.
    let modern = crate::environment::store_for_dialect("tcl9.0");
    if let Some(grammar) = modern.default_construction_grammar("oo::class") {
        for member in grammar.members {
            if let Some(lookup) =
                grammar.definition_member_lookup(member, modern.own_surface_query())
            {
                commands.insert(lookup.implementation);
            }
        }
    }
    commands
}

fn unavailable_host_commands(
    registry: &CommandRegistry,
    context: &ResolvedContext,
) -> BTreeSet<String> {
    let mut commands = unavailable_modern_commands(registry, context);
    commands.extend(
        tcl_registry::irules_policy::simulator_host_extension_exclusions()
            .iter()
            .map(|label| (*label).to_owned()),
    );
    commands
}

fn render_user_surface(commands: &BTreeSet<String>) -> String {
    let mut out = license_banner("#");
    let _ = write!(
        out,
        "# _user_surface_data.tcl -- AUTO-GENERATED from tcl-registry by `{GENERATED_BY}`\n#\n# DO NOT EDIT. Regenerate with:\n#   {GENERATED_BY}\n#\n# Modern core command availability includes qualified ensemble members.\n\nnamespace eval ::tmm {{\n    variable _gen_unavailable_modern_commands {{\n"
    );
    for command in commands {
        let _ = writeln!(out, "        {command}");
    }
    out.push_str("    }\n    variable _gen_runtime_compiler_refused {\n");
    for command in tcl_registry::irules_policy::compiler_refused_commands() {
        let _ = writeln!(out, "        {command}");
    }
    out.push_str("    }\n    variable _gen_runtime_namespace_members {\n");
    let registry = crate::environment::store_for_dialect("tcl8.4");
    let context = crate::environment::context_for_dialect("tcl8.4");
    let spec = context
        .resolve_spec(registry.facts(), "namespace")
        .expect("core namespace descriptor");
    for sub in spec.subcommands {
        if spec
            .resolve_subcommand_for_dialect(sub.name, Some(context.authoring_query()))
            .is_some()
        {
            let _ = writeln!(out, "        {}", sub.name);
        }
    }
    out.push_str("    }\n}\n");
    out
}

fn generated_files() -> Result<Vec<(&'static str, String)>> {
    let root = repo_root();
    let events = EventRegistry::build();
    // Stub availability uses the same resolved environment as LiveSession.
    let registry = crate::environment::store_for_dialect(IRULES_DIALECT);
    let irules_context = crate::environment::context_for_dialect(IRULES_DIALECT);
    let mocks = fs::read_to_string(root.join(HAND_WRITTEN_MOCKS_PATH))
        .with_context(|| format!("reading {HAND_WRITTEN_MOCKS_PATH}"))?;
    let roster = fs::read_to_string(root.join(SIMULATION_ROSTER_PATH))
        .with_context(|| format!("reading {SIMULATION_ROSTER_PATH}"))?;
    let labels = simulation_command_labels(&roster)?;
    Ok(vec![
        (MOCK_NAMES_PATH, render_mock_names(&labels)),
        (
            EVENT_DATA_PATH,
            render_event_data(events.master_order(), events.flow_chains(), &events),
        ),
        (
            USER_SURFACE_PATH,
            render_user_surface(&unavailable_host_commands(registry, irules_context)),
        ),
        (
            MOCK_STUBS_PATH,
            render_mock_stubs(&stub_entries(
                registry,
                irules_context,
                &handwritten_mock_names(&mocks),
            )),
        ),
    ])
}

/// Update or verify the registry-backed iRule-test Tcl assets.
pub fn run(check: bool) -> Result<ExitCode> {
    let root = repo_root();
    let mut drift = Vec::new();
    for (rel, content) in generated_files()? {
        let path = root.join(rel);
        if check {
            let current =
                fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
            if current != content {
                drift.push(rel);
            }
        } else if write_if_changed(&path, content)? {
            eprintln!("wrote {rel}");
        }
    }
    if check && !drift.is_empty() {
        eprintln!(
            "{} generated iRule-test data file(s) are stale — run `{GENERATED_BY}`:",
            drift.len()
        );
        for rel in drift {
            eprintln!("  - {rel}");
        }
        return Ok(ExitCode::from(1));
    }
    if check {
        eprintln!("OK: generated iRule-test data is in sync with tcl-registry.");
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_renderer_changes_when_registry_owned_event_data_changes() {
        crate::install_surfaces();
        let events = EventRegistry::build();
        let original = render_event_data(events.master_order(), events.flow_chains(), &events);
        let changed = [OrderEntry {
            event: "REGISTRY_MUTATION",
            profile_gates: &["TEST"],
        }];
        let mutated = render_event_data(&changed, events.flow_chains(), &events);
        assert_ne!(original, mutated);
        assert!(mutated.contains("REGISTRY_MUTATION"));
    }

    #[test]
    fn mock_renderer_changes_when_registry_owned_stub_data_changes() {
        let original = render_mock_stubs(&[MockStubEntry {
            mock_name: "http_header".to_owned(),
            category: "http".to_owned(),
            action: "header".to_owned(),
        }]);
        let mutated = render_mock_stubs(&[MockStubEntry {
            mock_name: "http_header".to_owned(),
            category: "http".to_owned(),
            action: "uri".to_owned(),
        }]);
        assert_ne!(original, mutated);
        assert!(mutated.contains("{http uri}"));
    }

    #[test]
    fn mock_table_keeps_authored_roster_labels_and_refuses_dynamic_lists() {
        let source = r"namespace eval ::itest::cmd {
            variable _gen_namespaced_commands {HTTP::header ::NS::inner::cmd :literal}
            variable _gen_toplevel_commands {traffic-group}
        }";
        let labels = simulation_command_labels(source).unwrap();
        assert_eq!(
            labels,
            BTreeSet::from([
                "HTTP::header".to_owned(),
                "::NS::inner::cmd".to_owned(),
                ":literal".to_owned(),
                "traffic-group".to_owned(),
            ])
        );
        let table = render_mock_names(&labels);
        assert!(table.contains("::NS::inner::cmd ::itest::cmd::ns_cmd"));
        assert!(table.contains(":literal ::itest::cmd::cmd_:literal"));
        assert!(!table.contains("::itest::cmd::ns_inner::cmd"));
        assert!(simulation_command_labels("namespace eval ::itest::cmd {variable _gen_namespaced_commands $dynamic; variable _gen_toplevel_commands {one}}").is_err());
    }

    #[test]
    fn authored_roster_projection_matches_the_checked_simulator_table() {
        let roster = include_str!("../../tcl-irule-test/tcl/_registry_data.tcl");
        let expected = include_str!("../../tcl-irule-test/tcl/_mock_names.tcl");
        let labels = simulation_command_labels(roster).unwrap();
        assert_eq!(render_mock_names(&labels), expected);
    }

    #[test]
    fn mock_name_follows_tcl_registration_convention() {
        assert_eq!(
            SimulatorMockName::for_label("HTTP::header")
                .unwrap()
                .suffix(),
            "http_header"
        );
        assert_eq!(
            SimulatorMockName::for_label("traffic-group")
                .unwrap()
                .suffix(),
            "cmd_traffic_group"
        );
        assert_eq!(
            SimulatorMockName::for_label("::tcl::path")
                .unwrap()
                .suffix(),
            "tcl_path"
        );
    }

    #[test]
    fn user_surface_blocks_modern_qualified_members_without_hiding_tmm_commands() {
        crate::install_surfaces();
        let registry = crate::environment::store_for_dialect(IRULES_DIALECT);
        let context = crate::environment::context_for_dialect(IRULES_DIALECT);
        let blocked = unavailable_host_commands(registry, context);
        assert!(
            blocked.contains("::alias"),
            "existing VM extension must stay excluded"
        );
        assert!(
            !unavailable_modern_commands(registry, context).contains("::alias"),
            "a VM extension is not modern Tcl"
        );
        assert!(
            !blocked.contains("::exists"),
            "Jim-only command is not modern Tcl"
        );
        for command in ["::dict", "::tcl::dict::create", "::coroutine", "::lmap"] {
            assert!(
                blocked.contains(command),
                "modern core command leaked: {command}"
            );
        }
        for command in ["::set", "::namespace", "::HTTP::host", "::when", "::after"] {
            assert!(
                !blocked.contains(command),
                "existing TMM command blocked: {command}"
            );
        }
    }

    #[test]
    fn mock_stubs_only_project_commands_visible_to_f5_irules() {
        crate::install_surfaces();
        let registry = crate::environment::store_for_dialect(IRULES_DIALECT);
        let context = crate::environment::context_for_dialect(IRULES_DIALECT);
        let entries = stub_entries(registry, context, &BTreeSet::new());
        let names: BTreeSet<_> = entries
            .iter()
            .map(|entry| entry.mock_name.as_str())
            .collect();

        // These are in the broad registry but unavailable to the iRules
        // profile; adding one to a default package must not leak a stub.
        for unavailable in [
            "aes_Decrypt",
            "base64_decode",
            "fileutil_cat",
            "ttk_button",
            "cmd_file",
            "cmd_exec",
        ] {
            assert!(
                !names.contains(unavailable),
                "unavailable command leaked into the iRules stub table: {unavailable}"
            );
        }

        // Registry-only iRules commands remain available for generic stub
        // dispatch; hand-written mocks are filtered separately by the caller.
        assert!(names.contains("access_session"));
        assert!(names.contains("aaa_acct_result"));
    }

    #[test]
    fn committed_files_match_registry_generation() {
        crate::install_surfaces();
        let root = repo_root();
        for (rel, content) in generated_files().expect("generate iRule-test data") {
            let current =
                fs::read_to_string(root.join(rel)).expect("read committed generated file");
            assert_eq!(current, content, "{rel} is stale — run `{GENERATED_BY}`");
        }
    }
}
