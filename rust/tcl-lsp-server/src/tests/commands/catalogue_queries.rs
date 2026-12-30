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

//! Registry and package queries.

use super::*;
use tcl_lsp_commands::catalogue_queries;

#[test]
fn tcl_installation_picker_selection_refuses_unrepresentable_native_paths() {
    let unicode = core_tcl_install::TclInstallation {
        version: "9.0".to_owned(),
        tcl_library: PathBuf::from("/opt/tcl9.0/lib/tcl9.0"),
        auto_path: vec![PathBuf::from("/opt/tcl9.0/lib")],
    };
    assert_eq!(
        tcl_installation_selection_paths(&unicode),
        Ok((
            "/opt/tcl9.0/lib/tcl9.0".to_owned(),
            vec!["/opt/tcl9.0/lib".to_owned()],
        )),
    );

    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt as _;
        let opaque = PathBuf::from(std::ffi::OsString::from_vec(
            b"/opt/tcl9.0/lib/\xff".to_vec(),
        ));
        let replacement_sibling = PathBuf::from("/opt/tcl9.0/lib/\u{fffd}");
        assert_ne!(opaque, replacement_sibling);
        let discovered = core_tcl_install::TclInstallation {
            version: "9.0".to_owned(),
            tcl_library: PathBuf::from("/opt/tcl9.0/lib/tcl9.0"),
            auto_path: vec![opaque],
        };
        assert_eq!(
            tcl_installation_selection_paths(&discovered),
            Err(TclInstallationSelectionUnavailable::NonUnicodeAutoPath),
        );
    }
}
#[test]
fn list_irule_events_command_returns_sorted_known_events() {
    crate::tests::install_surfaces();
    let out = catalogue_queries::list_irule_events();
    let names: Vec<&str> = out
        .get("events")
        .and_then(|v| v.as_array())
        .expect("events array")
        .iter()
        .filter_map(serde_json::Value::as_str)
        .collect();
    assert!(names.contains(&"HTTP_REQUEST"), "{names:?}");
    let mut sorted = names.clone();
    sorted.sort_unstable();
    assert_eq!(names, sorted, "events must be sorted");
}
#[test]
fn suggest_packages_echoes_symbol_with_list() {
    let args = vec![serde_json::json!("json::write")];
    let out = catalogue_queries::suggest_packages_for_symbol(&args);
    assert_eq!(
        out.get("symbol").and_then(|v| v.as_str()),
        Some("json::write")
    );
    assert!(
        out.get("suggestions")
            .is_some_and(serde_json::Value::is_array)
    );
}
#[test]
fn list_known_packages_reports_a_list() {
    let out = catalogue_queries::list_known_packages();
    assert!(out.get("packages").is_some_and(serde_json::Value::is_array));
}
