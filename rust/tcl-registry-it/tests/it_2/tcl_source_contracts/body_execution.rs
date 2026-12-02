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

use tcl_registry::CommandRegistry;
use tcl_registry::body_execution::{
    BodyExecutionSpec, DeferredBodyFrame, DeferredExecutionSpec, DeferredTrigger,
};

#[test]
fn deferred_global_entry_requires_actual_native_scheduling_policy() {
    crate::install_surfaces();
    use tcl_dialect::model::{DialectPoint, Release};
    let timer =
        BodyExecutionSpec::Deferred(DeferredExecutionSpec::native_global(DeferredTrigger::Timer));
    let idle =
        BodyExecutionSpec::Deferred(DeferredExecutionSpec::native_global(DeferredTrigger::Idle));
    let registry = CommandRegistry::build_default();
    let after = registry.get("after").expect("authored after");
    assert_eq!(after.body_execution, Some(timer));
    assert_eq!(
        after
            .subcommands
            .iter()
            .find(|sub| sub.name == "idle")
            .unwrap()
            .body_execution,
        Some(idle)
    );
    for descriptor in [BodyExecutionSpec::DeferredGlobalScript, timer, idle] {
        for release in [
            Release::TCL_8_4,
            Release::TCL_8_5,
            Release::TCL_8_6,
            Release::TCL_9_0,
            Release::TCL_9_1,
            Release::JIM_0_84,
        ] {
            let dialect =
                tcl_native_model::InvocationDialect::of_point(DialectPoint::canonical(release));
            assert_eq!(
                descriptor.deferred_entry_frame(dialect),
                Some(DeferredBodyFrame::Global)
            );
        }
        let host = tcl_native_model::InvocationDialect::of_profile(
            tcl_dialect::DialectProfile::find("f5-irules").expect("host profile"),
        );
        assert_eq!(descriptor.deferred_entry_frame(host), None);
        let unknown = tcl_native_model::InvocationDialect {
            native_family: None,
            core_point: None,
            tcl_version: None,
            ..host
        };
        assert_eq!(descriptor.deferred_entry_frame(unknown), None);
        let mut conflict =
            tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V8_6);
        conflict.core_point = Some(DialectPoint::canonical(Release::TCL_9_1));
        assert_eq!(descriptor.deferred_entry_frame(conflict), None);
    }
}
