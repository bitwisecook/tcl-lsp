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

//! Tests for the BIG-IP code-action provider.
//!
//! What the provider does
//! `tcl_ide_f5::bigip::bigip_code_actions(source, range, uri, version)` walks
//! the parsed BIG-IP config for the stanza covering the cursor and emits:
//!
//!   * "Rename <full-path>…"  → `editor.action.rename` command
//!   * "Rename partition '<n>'…" (only on `auth partition`, never `/Common`)
//!     → `tclLsp.renamePartition` command with arguments `[uri, <bare-name>]`
//!     (plus the document version it was read from, when known), and NO
//!     pre-baked workspace edit.
//!
//! The provider is a small arm over existing data: `tcl-lsp-core`'s own
//! self-contained stanza parser (`src/bigip.rs`, already powering BIG-IP
//! documentSymbols) decomposes every `module object-type identifier { … }`
//! stanza with its source range. An `ActionCommand` carries a
//! `string_args: Vec<String>` field so a command can carry the `uri` /
//! bare-partition-name textual arguments the BIG-IP commands require (the
//! integer-position rename command leaves `string_args` empty). A
//! `pub(crate) parse_stanzas` helper in `src/bigip.rs` reuses the existing
//! `extract_blocks` / `parse_header` machinery.
//!
//! Out of scope for this provider file
//! The `run_rename_partition` LSP *wrapper* drives the F5 query engine's
//! `rename_partition` builtin cascade to build the `WorkspaceEdit` (cascade +
//! Common-refusal + name validation + reparse guard). The engine itself lives
//! in the *separate* `tcl-bigip-query` crate
//! (`builtins/rename.rs::bi_rename_partition` — name validation "partition
//! names must match [A-Za-z0-9_.-]+" and both-direction `/Common` refusal),
//! covered by `f5-cli/tests/query_mutation_parity.rs`. The LSP *glue*
//! (`run_rename_partition`: JSON-quote args → `run_query` → reparse guard →
//! single-file `WorkspaceEdit`) belongs in `tcl-lsp-server` (it would force
//! `tcl-lsp-core` to depend on `tcl-bigip-query`), not in a minimal
//! `code_actions.rs` arm — see the notes near the end of this file.
//!
//! Presentation vs semantic split
//! A code ACTION is an editor-presentation / LSP-wire artefact: its TITLE,
//! its KIND, its COMMAND id + arguments, and whether it carries an EDIT are
//! a structural contract, not a Tcl/tclsh runtime value. Everything here is
//! asserted STRUCTURALLY and directly — there is no Tcl to run (a BIG-IP
//! `.conf` is config, not a script), so no tclsh oracle applies.

use tcl_ide_f5::bigip::bigip_code_actions;
use tcl_ide_model::positions::LspRange;
use tcl_lsp_core::code_actions::{ActionKind, CodeAction};

// Harness — a zero-width range at the start of `line`
// (BIG-IP code actions key on `range.start.line`).

/// A zero-width LSP range at `(line, 0)`.
fn range_at(line: u32) -> LspRange {
    LspRange {
        start_line: line,
        start_character: 0,
        end_line: line,
        end_character: 0,
    }
}

const URI: &str = "file:///t.conf";

/// Find the single action whose title starts with `prefix`.
fn action_titled<'a>(actions: &'a [CodeAction], prefix: &str) -> Option<&'a CodeAction> {
    actions.iter().find(|a| a.title.starts_with(prefix))
}

// Non-BIG-IP text yields no actions

/// Plain comment text parses to zero stanzas → no actions.
#[test]
fn no_actions_for_non_bigip_text() {
    let actions = bigip_code_actions("# not bigip\n", range_at(0), URI, None);
    assert!(
        actions.is_empty(),
        "non-BIG-IP text must yield no actions, got: {actions:?}"
    );
}

// Rename action for the object at the cursor

/// Cursor inside a parsed stanza → a `Rename <full-path>…` action whose
/// command is the editor's standard `editor.action.rename`.
/// The rename action's title starts with "Rename /`Common/web_pool`" and its
/// command is `editor.action.rename`.
#[test]
fn rename_action_for_object_at_cursor() {
    let source = "ltm pool /Common/web_pool { }\n";
    let actions = bigip_code_actions(source, range_at(0), URI, None);

    let rename = action_titled(&actions, "Rename /Common/web_pool")
        .expect("expected a 'Rename /Common/web_pool…' action");
    // RefactorRewrite kind (LSP `CodeActionKind.RefactorRewrite`).
    assert_eq!(rename.kind, ActionKind::RefactorRewrite);
    let cmd = rename
        .command
        .as_ref()
        .expect("rename action must carry a command");
    assert_eq!(cmd.command, "editor.action.rename");
    // The uri is forwarded so the editor knows which document to rename in.
    assert_eq!(cmd.string_args, vec![URI.to_string()]);
    // It is a "trigger the rename UI" action — no pre-baked edit.
    assert!(
        rename.edits.is_empty(),
        "rename-object action must not carry a pre-baked edit"
    );
}

/// The full-path in the title is exactly the stanza identifier (the
/// partition-qualified path), not the bare leaf name.
#[test]
fn rename_action_title_uses_full_path() {
    let source = "ltm pool /Common/web_pool { }\n";
    let actions = bigip_code_actions(source, range_at(0), URI, None);
    assert!(
        action_titled(&actions, "Rename /Common/web_pool\u{2026}").is_some(),
        "title should be the full path with an ellipsis, got: {:?}",
        actions.iter().map(|a| &a.title).collect::<Vec<_>>()
    );
}

/// A non-partition object (a pool) offers ONLY the object-rename action —
/// no partition-rename action leaks onto it.
#[test]
fn pool_stanza_offers_only_object_rename() {
    let source = "ltm pool /Common/web_pool { }\n";
    let actions = bigip_code_actions(source, range_at(0), URI, None);
    assert_eq!(
        actions.len(),
        1,
        "pool: exactly one action, got: {actions:?}"
    );
    assert!(
        actions
            .iter()
            .all(|a| !a.title.contains("Rename partition")),
        "a pool stanza must not offer a partition rename"
    );
}

// Rename-partition action on a partition stanza

/// An `auth partition` stanza gets an extra `Rename partition '<name>'…`
/// action that triggers `tclLsp.renamePartition` with `[uri, name]` and
/// carries NO pre-baked edit (the user supplies the real name; the cascade
/// runs through the query engine on accept).
#[test]
fn rename_partition_action_on_partition_stanza() {
    let source =
        "auth partition Tenant_A { default-route-domain 0 }\nltm pool /Tenant_A/web_pool { }\n";
    let actions = bigip_code_actions(source, range_at(0), URI, None);

    let partition = action_titled(&actions, "Rename partition")
        .expect("expected a 'Rename partition …' action on the partition stanza");
    // No pre-baked workspace edit — the action triggers a command.
    assert!(
        partition.edits.is_empty(),
        "partition rename must not carry a pre-baked edit"
    );
    let cmd = partition
        .command
        .as_ref()
        .expect("partition action must carry a command");
    assert_eq!(cmd.command, "tclLsp.renamePartition");
    // Arguments are exactly `[uri, "Tenant_A"]`.
    assert_eq!(
        cmd.string_args,
        vec![URI.to_string(), "Tenant_A".to_string()]
    );
    assert_eq!(partition.kind, ActionKind::RefactorRewrite);
}

/// The bare partition name (no leading slash) is exact in the title.
#[test]
fn partition_action_title_uses_bare_name() {
    let source = "auth partition Tenant_A { default-route-domain 0 }\n";
    let actions = bigip_code_actions(source, range_at(0), URI, None);
    assert!(
        action_titled(&actions, "Rename partition 'Tenant_A'\u{2026}").is_some(),
        "expected bare-name partition title, got: {:?}",
        actions.iter().map(|a| &a.title).collect::<Vec<_>>()
    );
}

/// On a partition stanza BOTH actions appear: the generic object rename
/// AND the partition rename (the partition is also a renameable object).
#[test]
fn partition_stanza_offers_both_actions() {
    let source = "auth partition Tenant_A { default-route-domain 0 }\n";
    let actions = bigip_code_actions(source, range_at(0), URI, None);
    assert_eq!(actions.len(), 2, "partition: two actions, got: {actions:?}");
    // The generic rename uses the editor rename command + the partition
    // identifier as its full path.
    let obj_rename =
        action_titled(&actions, "Rename Tenant_A\u{2026}").expect("object-rename action");
    assert_eq!(
        obj_rename.command.as_ref().unwrap().command,
        "editor.action.rename"
    );
    // The partition rename uses the dedicated command.
    let part_rename = action_titled(&actions, "Rename partition").expect("partition-rename action");
    assert_eq!(
        part_rename.command.as_ref().unwrap().command,
        "tclLsp.renamePartition"
    );
}

// No partition-rename action for the /Common partition

/// `rename_partition` refuses `/Common`, so the provider does not offer a
/// partition-rename action on the `Common` stanza (the generic object
/// rename is still offered).
#[test]
fn no_partition_rename_action_for_common_partition() {
    let source = "auth partition Common { description default }\nltm pool /Common/web_pool { }\n";
    let actions = bigip_code_actions(source, range_at(0), URI, None);
    assert!(
        actions
            .iter()
            .all(|a| !a.title.contains("Rename partition")),
        "no partition rename for /Common, got: {:?}",
        actions.iter().map(|a| &a.title).collect::<Vec<_>>()
    );
    // The plain object rename IS still present on the Common stanza.
    assert!(
        action_titled(&actions, "Rename Common\u{2026}").is_some(),
        "object rename should still be offered on the Common partition stanza"
    );
}

/// An absolute `/<partition>` identifier names its one component, read by the
/// shared object-path owner; a spelling with an empty or further component is
/// not a partition name, so no partition rename is offered for it (a local
/// strip of every leading slash used to turn `//Tenant_A` into `Tenant_A`).
#[test]
fn partition_argument_comes_from_the_shared_object_path_owner() {
    let absolute = bigip_code_actions("auth partition /Tenant_A { }\n", range_at(0), URI, None);
    let action = action_titled(&absolute, "Rename partition 'Tenant_A'\u{2026}")
        .expect("absolute partition identifier");
    assert_eq!(
        action.command.as_ref().unwrap().string_args,
        vec![URI.to_string(), "Tenant_A".to_string()]
    );
    for source in [
        "auth partition //Tenant_A { }\n",
        "auth partition /Tenant_A/x { }\n",
        "auth partition /Common { }\n",
    ] {
        let actions = bigip_code_actions(source, range_at(0), URI, None);
        assert!(
            actions
                .iter()
                .all(|a| !a.title.contains("Rename partition")),
            "{source:?}: {:?}",
            actions.iter().map(|a| &a.title).collect::<Vec<_>>()
        );
    }
}

/// The document version the stanza was read from travels with the deferred
/// partition rename as its one integer argument, so the host can refuse the
/// rename once the document has moved on; without a known version none is
/// invented.
#[test]
fn partition_rename_carries_the_version_it_was_offered_at() {
    let source = "auth partition Team1 { }\n";
    let versioned = bigip_code_actions(source, range_at(0), URI, Some(7));
    let command = action_titled(&versioned, "Rename partition 'Team1'\u{2026}")
        .and_then(|action| action.command.as_ref())
        .expect("partition rename");
    assert_eq!(
        command.string_args,
        vec![URI.to_string(), "Team1".to_string()]
    );
    assert_eq!(command.args, vec![7]);

    let unversioned = bigip_code_actions(source, range_at(0), URI, None);
    let command = action_titled(&unversioned, "Rename partition 'Team1'\u{2026}")
        .and_then(|action| action.command.as_ref())
        .expect("partition rename");
    assert!(command.args.is_empty(), "{:?}", command.args);
}

// No actions when the cursor is outside any stanza

/// Cursor on a blank line between stanzas → no actions (no stanza range
/// covers that line). With `source = "\n\nltm pool /Common/p { }\n"`,
/// cursor line 0 yields `[]`.
#[test]
fn no_actions_when_cursor_outside_any_stanza() {
    let source = "\n\nltm pool /Common/p { }\n";
    let actions = bigip_code_actions(source, range_at(0), URI, None);
    assert!(
        actions.is_empty(),
        "cursor on a blank line must yield no actions, got: {actions:?}"
    );
}

/// Sanity counter-check: the SAME document, with the cursor moved onto the
/// pool's line (line 2), DOES yield the object-rename action — proving the
/// emptiness above is about cursor position, not a parse failure.
#[test]
fn cursor_on_the_stanza_line_does_yield_an_action() {
    let source = "\n\nltm pool /Common/p { }\n";
    let actions = bigip_code_actions(source, range_at(2), URI, None);
    assert!(
        action_titled(&actions, "Rename /Common/p\u{2026}").is_some(),
        "cursor on the pool line should offer its rename, got: {:?}",
        actions.iter().map(|a| &a.title).collect::<Vec<_>>()
    );
}

// Extra structural robustness (guard the new arm)

/// Empty source → no actions, no panic.
#[test]
fn empty_source_yields_no_actions() {
    assert_eq!(
        bigip_code_actions("", range_at(0), URI, None),
        Vec::<CodeAction>::new()
    );
}

/// An out-of-range cursor line (past the end of the document) yields no
/// actions and does not panic.
#[test]
fn out_of_range_cursor_is_safe() {
    let source = "ltm pool /Common/web_pool { }\n";
    let actions = bigip_code_actions(source, range_at(9999), URI, None);
    assert!(actions.is_empty(), "out-of-range cursor: no actions");
}

/// A nameless global singleton (`auth password-policy { … }`, empty
/// identifier) is not a rename target — there is no path to rename — so it
/// yields no actions even with the cursor on it.
#[test]
fn nameless_singleton_is_not_a_rename_target() {
    let source = "auth password-policy {\n    lockout-duration 10\n}\n";
    let actions = bigip_code_actions(source, range_at(0), URI, None);
    assert!(
        actions.is_empty(),
        "nameless singleton must not offer a rename, got: {actions:?}"
    );
}

/// A multi-line stanza covers every interior line: cursor on the closing
/// brace line still resolves to the enclosing object.
#[test]
fn cursor_inside_multiline_stanza_resolves_object() {
    let source = "ltm pool /Common/web_pool {\n    members {\n        1.2.3.4:80 { }\n    }\n}\n";
    // Line 4 is the stanza's closing brace.
    let actions = bigip_code_actions(source, range_at(4), URI, None);
    assert!(
        action_titled(&actions, "Rename /Common/web_pool\u{2026}").is_some(),
        "cursor on the closing-brace line should still resolve the pool, got: {:?}",
        actions.iter().map(|a| &a.title).collect::<Vec<_>>()
    );
}

// Not covered here: `run_rename_partition`, the LSP wrapper that builds a
// WorkspaceEdit by running the `rename_partition(old, new)` query-DSL
// expression through the F5 query engine. That wrapper has no
// `tcl-lsp-core` home: it would force a dependency on the `tcl-bigip-query`
// crate and reproduce the JSON-quote → `run_query` → reparse-guard →
// WorkspaceEdit glue, which is LSP-server territory, not a
// `code_actions.rs` arm.
//
// The underlying engine is implemented and tested elsewhere:
//   * `tcl-bigip-query/src/builtins/rename.rs::bi_rename_partition` performs
//     name validation ("partition names must match [A-Za-z0-9_.-]+")
//     and both-direction `/Common` refusal.
//   * `f5-cli/tests/query_mutation_parity.rs` covers the cascade rewrite.
//
// The LSP layer does not drive a rename through the query engine itself:
// the `run_rename_partition` wrapper (DSL build + run_query + reparse
// guard + single-file WorkspaceEdit), the safe JSON-quoting of its
// arguments, and the user-facing `/Common` refusal all belong to that
// wrapper — the engine already performs the validation and the refusal;
// the wrapper only surfaces them as an LSP result.
//
// Also outside this file's scope: the `tclLsp.renamePartition`
// execute_command verb in tcl-lsp-server that the emitted action's command
// targets, and the server-side forwarding of `ActionCommand.string_args`
// into the lifted LSP command arguments (the server currently forwards
// only the integer `args`). The provider arm and its command payload are
// complete and tested above.
