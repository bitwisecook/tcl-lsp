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

use bpf_tcl_ir::ir::ProgType;
use bpf_tcl_ir::loader::{KernelOps, LoaderError, State};
use bpf_tcl_ir::{Deployment, DeploymentPlan, ModelKernel, compile_module};

fn plan(name: &str, src: &str) -> DeploymentPlan {
    let module = compile_module(src).expect("compiles");
    DeploymentPlan::from_module(name, &module)
}

const TWO_XDP: &str = "when XDP priority 10 { pass }\nwhen XDP priority 20 { pass }\n";

#[test]
fn pin_paths_are_unique_and_ownership_labelled() {
    crate::install_surfaces();
    let p = plan("deploy-a", TWO_XDP);
    assert_eq!(p.programs.len(), 2);
    assert!(
        p.programs[0]
            .pin
            .starts_with("/sys/fs/bpf/bpftcl/deploy-a/")
    );
    assert_ne!(p.programs[0].pin, p.programs[1].pin);
    assert!(p.owns_pin(&p.programs[0].pin));
    assert!(!p.owns_pin("/sys/fs/bpf/bpftcl/other/xdp_0"));
}

#[test]
fn full_lifecycle_load_attach_detach_leaks_nothing() {
    crate::install_surfaces();
    let mut d = Deployment::new(plan("d1", TWO_XDP), ModelKernel::new());
    assert_eq!(d.state(), State::Planned);
    d.load().unwrap();
    assert_eq!(d.state(), State::Loaded);
    assert_eq!(d.kernel().live_program_count(), 2);
    d.attach().unwrap();
    assert_eq!(d.state(), State::Attached);
    assert_eq!(d.kernel().pin_count(), 2);
    let status = d.status();
    assert_eq!(status.attached, 2);
    assert_eq!(status.pins.len(), 2);
    d.detach().unwrap();
    assert_eq!(d.state(), State::Detached);
    // Every owned resource removed.
    assert_eq!(d.kernel().pin_count(), 0);
    assert_eq!(d.kernel().live_program_count(), 0);
}

#[test]
fn partial_load_failure_rolls_back_every_program() {
    crate::install_surfaces();
    // Fail the second load; the first must be cleaned up (all-or-nothing).
    let mut d = Deployment::new(plan("d2", TWO_XDP), ModelKernel::new().failing_load_at(1));
    let err = d.load().unwrap_err();
    assert!(matches!(err, LoaderError::VerifierRejected(_)));
    assert_eq!(d.state(), State::Planned);
    assert_eq!(d.kernel().live_program_count(), 0, "no orphan programs");
}

#[test]
fn partial_attach_failure_rolls_back_links_and_stays_loaded() {
    crate::install_surfaces();
    let mut d = Deployment::new(plan("d3", TWO_XDP), ModelKernel::new().failing_attach_at(1));
    d.load().unwrap();
    let err = d.attach().unwrap_err();
    assert!(matches!(err, LoaderError::AttachFailed(_)));
    assert_eq!(d.state(), State::Loaded, "attach failure returns to Loaded");
    assert_eq!(d.kernel().pin_count(), 0, "no orphan pins after rollback");
    // Programs remain loaded (rollback is of the attach, not the load).
    assert_eq!(d.kernel().live_program_count(), 2);
    // Recovery: detach cleans up the still-loaded programs.
    d.detach().unwrap();
    assert_eq!(d.kernel().live_program_count(), 0);
}

#[test]
fn refuses_to_attach_over_a_foreign_pin() {
    crate::install_surfaces();
    let p = plan("d4", "when XDP { pass }\n");
    let foreign = p.programs[0].pin.clone();
    let mut d = Deployment::new(
        p,
        ModelKernel::new().with_foreign_pin(&foreign, "someone-else"),
    );
    d.load().unwrap();
    let err = d.attach().unwrap_err();
    assert!(matches!(err, LoaderError::ForeignPin { .. }));
    // The foreign pin is untouched.
    assert_eq!(
        d.kernel().pin_owner(&foreign).as_deref(),
        Some("someone-else")
    );
}

#[test]
fn detach_never_removes_a_foreign_pin() {
    crate::install_surfaces();
    // A deployment whose plan pin collides with a foreign owner: detach must
    // refuse rather than delete someone else's pin.
    let p = plan("d5", "when XDP { pass }\n");
    let pin = p.programs[0].pin.clone();
    let mut kernel = ModelKernel::new();
    // Manually simulate: our link exists but the pin is owned by another.
    kernel = kernel.with_foreign_pin(&pin, "intruder");
    let mut d = Deployment::new(p, kernel);
    d.load().unwrap();
    // Attach refuses (foreign pin), so nothing of ours is attached.
    assert!(d.attach().is_err());
    // Detach the loaded-only deployment: it has no owned links, and must not
    // remove the intruder's pin.
    d.detach().unwrap();
    assert_eq!(d.kernel().pin_owner(&pin).as_deref(), Some("intruder"));
}

#[test]
fn out_of_order_steps_are_rejected() {
    crate::install_surfaces();
    let mut d = Deployment::new(plan("d6", TWO_XDP), ModelKernel::new());
    // attach before load
    assert!(matches!(
        d.attach().unwrap_err(),
        LoaderError::BadState { .. }
    ));
    // test-run before load
    assert!(matches!(
        d.test_run(0, &[]).unwrap_err(),
        LoaderError::BadState { .. }
    ));
}

#[test]
fn test_run_returns_a_value_for_supported_types() {
    crate::install_surfaces();
    let mut d = Deployment::new(plan("tr", "when XDP { pass }\n"), ModelKernel::new());
    d.load().unwrap();
    assert!(d.test_run(0, &[0u8; 64]).is_ok());
}

#[test]
fn test_run_rejects_unsupported_program_types() {
    crate::install_surfaces();
    let mut d = Deployment::new(
        plan("tr2", "when XDP { pass }\n"),
        ModelKernel::new().without_test_run_for(ProgType::Xdp),
    );
    d.load().unwrap();
    assert!(matches!(
        d.test_run(0, &[]).unwrap_err(),
        LoaderError::TestRunUnsupported(ProgType::Xdp)
    ));
}
