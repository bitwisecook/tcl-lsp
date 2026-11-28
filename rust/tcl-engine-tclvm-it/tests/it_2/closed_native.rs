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

//! The closed-source Native consumer and the private application VM, through
//! their public entry points.

use std::sync::Arc;

use tcl_engine_tclvm::{PrivateApplicationVm, execute_optimised_closed_source};
use tcl_registry::CommandRegistry;
use tcl_runtime_api::closed_native_consumer::ClosedSourceRefusal;

const PLAIN: &str = "set x 1\nputs [expr {$x + 1}]\nputs $x\n";

#[test]
fn private_consumer_preserves_the_complete_transcript() {
    crate::install_surfaces();
    crate::install_surfaces();
    let output =
        execute_optimised_closed_source(PLAIN.into(), tcl_dialect::TclVersion::V8_6).unwrap();
    assert_eq!(output.transcript.stdout, b"2\n1\n");
    assert_eq!(output.transcript.stderr.as_slice(), b"");
    assert!(output.rewritten_source.contains("puts 2"));
    assert!(output.rewritten_source.contains("puts 1"));
    for (source, stdout) in [
        (
            "set x 7; puts [expr {$x - 3}]; puts $x",
            b"4\n7\n".as_slice(),
        ),
        (
            "set x 7; puts [expr {$x * 3}]; puts $x",
            b"21\n7\n".as_slice(),
        ),
        (
            "set x 7; puts [expr {($x - 3) * ($x + 2)}]; puts $x",
            b"36\n7\n".as_slice(),
        ),
    ] {
        let output =
            execute_optimised_closed_source(source.into(), tcl_dialect::TclVersion::V8_6).unwrap();
        assert_eq!(output.transcript.stdout, stdout, "{source}");
        assert_eq!(output.transcript.stderr, [] as [u8; 0]);
    }
}

fn profile() -> &'static tcl_dialect::DialectProfile {
    tcl_registry::model::ingress::resolve_known_environment("tcl9.1")
        .and_then(|environment| environment.catalogue_profile())
        .unwrap()
}

fn registry() -> Arc<CommandRegistry> {
    Arc::new(CommandRegistry::build_default().project_for_profile(profile()))
}

fn private(candidate: &str, commands: &[&str], scalars: &[&str]) -> PrivateApplicationVm {
    let registry = registry();
    let key = registry.snapshot().semantic_key();
    PrivateApplicationVm::new(
        &registry,
        &key,
        candidate,
        commands.iter().map(|name| (*name).to_owned()).collect(),
        scalars.iter().map(|name| (*name).to_owned()).collect(),
    )
    .expect("private application VM")
}

fn on_worker<T: Send + 'static>(body: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(body)
        .unwrap()
        .join()
        .unwrap()
}

#[test]
fn an_admitted_candidate_runs_once() {
    crate::install_surfaces();
    on_worker(|| {
        let candidate = "set y 3\nputs $y\nputs {a b}\n";
        let vm = private(candidate, &["puts", "set"], &["y"]);
        // Admission already proves every PUSH literal under the closure.
        let prepared = vm.prepare(candidate).expect("admitted");
        // A plain top-level module carries only its structural labels.
        for labels in [
            &prepared.module().top_level.labels,
            &prepared.module().top_level_body.labels,
        ] {
            let mut kinds = labels
                .keys()
                .map(|label| label.trim_end_matches(|c: char| c.is_ascii_digit()))
                .collect::<Vec<_>>();
            kinds.sort_unstable();
            kinds.dedup();
            assert_eq!(kinds, ["cmd_end_", "entry_", "exit_"]);
        }
        let transcript = vm.execute(prepared).expect("executed");
        assert_eq!(transcript.stdout, b"3\na b\n");
    });
}

#[test]
fn a_registry_without_the_plan_key_is_refused() {
    crate::install_surfaces();
    on_worker(|| {
        let stock = registry();
        let foreign = CommandRegistry::build_default().snapshot().semantic_key();
        assert_eq!(
            PrivateApplicationVm::new(&stock, &foreign, "puts 1", vec!["puts".into()], vec![])
                .err(),
            Some(ClosedSourceRefusal::Currency)
        );
    });
}

#[test]
fn other_source_and_unlisted_commands_are_refused() {
    crate::install_surfaces();
    on_worker(|| {
        let vm = private("puts 1", &["puts"], &[]);
        assert_eq!(
            vm.prepare("puts 2").err(),
            Some(ClosedSourceRefusal::Source)
        );
        let vm = private("set y 1", &["puts"], &[]);
        let prepared = vm
            .prepare("set y 1")
            .expect("compiles; set is not retained");
        assert_eq!(
            vm.execute(prepared).err(),
            Some(ClosedSourceRefusal::Execution)
        );
    });
}

#[test]
fn a_caught_limit_breach_and_a_long_value_are_refused() {
    crate::install_surfaces();
    on_worker(|| {
        let long = format!("puts {}", "x".repeat(300));
        let vm = private(&long, &["puts"], &[]);
        let prepared = vm.prepare(&long).expect("admitted");
        assert_eq!(
            vm.execute(prepared).err(),
            Some(ClosedSourceRefusal::Execution)
        );
        let many = "puts 1\n".repeat(300);
        let vm = private(&many, &["puts"], &[]);
        let prepared = vm.prepare(&many).expect("admitted");
        assert_eq!(
            vm.execute(prepared).err(),
            Some(ClosedSourceRefusal::Execution)
        );
    });
}

#[test]
fn private_hook_bootstrap_retains_actual_native_release() {
    crate::install_surfaces();
    std::thread::spawn(|| {
        let (mut engine, retained) =
            tcl_engine_tclvm::private_application_hook_engine(tcl_dialect::TclVersion::V9_1, true)
                .expect("private C9.1 bootstrap");
        assert_eq!(
            engine.vm_mut().runtime_version(),
            tcl_dialect::TclVersion::V9_1
        );
        assert_eq!(engine.release(), Some("tcl9.1"));
        assert!(retained.check_quiet_host().is_ok());
        drop(engine);
        drop(retained);
    })
    .join()
    .expect("private hook owner joined");
}
