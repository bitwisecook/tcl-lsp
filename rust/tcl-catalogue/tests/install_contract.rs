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

//! The install contract. Each check runs in a child process of this harness
//! with no surface set installed, because a process installs once. A read
//! before any install panics with the documented message, an install is
//! idempotent for the same list, a different list is a conflict, and the
//! shipped list plus one more surface is a list of its own.

use std::process::Command;

use tcl_catalogue::SHIPPED;
use tcl_registry::{
    CommandRegistry, CommandSpec, HookTable, InstallConflict, NOT_INSTALLED, Placement, SpecCell,
    SpecSource, Surface,
};

const CHILD: &str = "TCL_CATALOGUE_INSTALL_CONTRACT_CHILD";

static TCL_ONLY: [&Surface; 1] = [&tcl_dialect_tcl::SURFACE];

fn no_specs() -> Vec<&'static CommandSpec> {
    Vec::new()
}

static PROBE: Surface = Surface {
    id: "probe",
    label: "probe",
    blurb: "An empty surface for the install contract.",
    source_dir: "rust/tcl-catalogue/tests",
    specs: SpecSource::Registered(no_specs),
    placement: Placement::Family,
    views: &[],
    hooks: &HookTable::EMPTY,
    document_grammar: None,
    in_universe: false,
    on_install: None,
    cell: SpecCell::new(),
};

/// Run the test `name` in a child process. Returns the child's success and
/// its output.
fn in_child(name: &str) -> (bool, String) {
    let output = Command::new(std::env::current_exe().expect("the harness path"))
        .args(["--exact", name, "--nocapture", "--test-threads", "1"])
        .env(CHILD, name)
        .output()
        .expect("run the child");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output.status.success(), text)
}

fn is_child(name: &str) -> bool {
    std::env::var(CHILD).is_ok_and(|child| child == name)
}

#[test]
fn an_uninstalled_read_panics_and_an_install_is_idempotent() {
    const NAME: &str = "an_uninstalled_read_panics_and_an_install_is_idempotent";
    if !is_child(NAME) {
        let (ok, text) = in_child(NAME);
        assert!(ok, "{text}");
        return;
    }
    let read = std::panic::catch_unwind(CommandRegistry::build_default);
    let message = read.expect_err("a read before any install panics");
    let message = message
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| message.downcast_ref::<&str>().copied())
        .expect("a string panic");
    assert_eq!(message, NOT_INSTALLED);
    assert!(message.contains("tcl_catalogue::install"), "{message}");
    assert!(message.contains("01-surface-input.md"), "{message}");
    assert!(tcl_registry::try_installed().is_none());

    let subset = CommandRegistry::from_surfaces(&TCL_ONLY);
    assert!(
        subset.get("set").is_some(),
        "from_surfaces reads no installed set"
    );
    assert!(tcl_registry::try_installed().is_none());

    let set = tcl_catalogue::install().expect("the first install");
    assert!(std::ptr::eq(
        set,
        tcl_catalogue::install().expect("the same list again")
    ));
    let conflict: InstallConflict = tcl_registry::install(&TCL_ONLY).expect_err("a different list");
    assert_eq!(conflict.offered, vec!["tcl"]);
    assert_eq!(conflict.installed.len(), SHIPPED.len());
    assert!(CommandRegistry::build_default().get("set").is_some());
}

#[test]
fn the_shipped_list_with_one_more_surface_is_its_own_list() {
    const NAME: &str = "the_shipped_list_with_one_more_surface_is_its_own_list";
    if !is_child(NAME) {
        let (ok, text) = in_child(NAME);
        assert!(ok, "{text}");
        return;
    }
    let with_last =
        tcl_catalogue::install_with!(&PROBE).expect("the shipped list plus one installs");
    assert_eq!(with_last.surfaces().len(), SHIPPED.len() + 1);
    assert!(
        tcl_catalogue::install_with!(&PROBE).is_ok(),
        "a second call site naming the same surface installs the same list"
    );
    let conflict = tcl_catalogue::install().expect_err("the shipped list alone differs");
    assert_eq!(conflict.installed.len(), SHIPPED.len() + 1);
}
