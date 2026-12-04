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

//! Commands and their arguments in public LSP code action responses.

use ls_types::{CodeActionOrCommand, Command};
use tcl_ide_edit::{ActionCommand, ActionKind, CodeAction};
use tcl_lsp_navigation::code_actions::{lift_bigip_code_actions, lift_versioned_code_actions};

fn projected_command(actions: Vec<CodeActionOrCommand>) -> Command {
    let [action]: [CodeActionOrCommand; 1] = actions.try_into().expect("exactly one response");
    let CodeActionOrCommand::CodeAction(action) = action else {
        panic!("expected the response to contain a code action");
    };
    action.command.expect("the action offers a command")
}

#[test]
fn action_command_forwards_string_args_for_bigip_rename_partition() {
    // The BIG-IP code-action provider emits `tclLsp.renamePartition`
    // with `string_args = [uri, partition]`.  The server conversion must
    // forward those — dropping `string_args` left the rename action
    // argument-less and the client could not run it.
    let cmd = ActionCommand {
        command: "tclLsp.renamePartition".to_string(),
        args: Vec::new(),
        string_args: vec!["file:///c.conf".to_string(), "MyPartition".to_string()],
    };
    let uri = "file:///c.conf".parse().unwrap();
    let action = CodeAction::new(
        "Rename partition".into(),
        Vec::new(),
        ActionKind::Refactor,
        Some(cmd),
    );
    let lsp = projected_command(lift_bigip_code_actions(vec![action], &uri, None));
    assert_eq!(lsp.command, "tclLsp.renamePartition");
    assert_eq!(
        lsp.arguments,
        Some(vec![
            serde_json::json!("file:///c.conf"),
            serde_json::json!("MyPartition"),
        ]),
    );
}

#[test]
fn action_command_forwards_string_args_for_editor_rename() {
    // `editor.action.rename` carries just `[uri]`.
    let cmd = ActionCommand {
        command: "editor.action.rename".to_string(),
        args: Vec::new(),
        string_args: vec!["file:///c.conf".to_string()],
    };
    let uri = "file:///c.conf".parse().unwrap();
    let action = CodeAction::new("Rename".into(), Vec::new(), ActionKind::Refactor, Some(cmd));
    let lsp = projected_command(lift_bigip_code_actions(vec![action], &uri, None));
    assert_eq!(
        lsp.arguments,
        Some(vec![serde_json::json!("file:///c.conf")]),
    );
}

#[test]
fn action_command_preserves_integer_position_args() {
    // The post-extract rename (`tclLsp.renameSymbolAtPosition`) carries
    // integer position args `[line, start, end]` and no string args —
    // the existing behaviour must be unchanged by the string_args
    // forwarding (the ints stay JSON numbers, in order).
    let cmd = ActionCommand {
        command: "tclLsp.renameSymbolAtPosition".to_string(),
        args: vec![0, 4, 11],
        string_args: Vec::new(),
    };
    let uri = "file:///c.tcl".parse().unwrap();
    let action = CodeAction::new(
        "Rename symbol".into(),
        Vec::new(),
        ActionKind::RefactorExtract,
        Some(cmd),
    );
    let lsp = projected_command(lift_versioned_code_actions(
        vec![action],
        &uri,
        1,
        "set x 1",
        None,
    ));
    assert_eq!(
        lsp.arguments,
        Some(vec![
            serde_json::json!(0),
            serde_json::json!(4),
            serde_json::json!(11),
        ]),
    );
}
