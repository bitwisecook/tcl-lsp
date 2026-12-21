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

//! Embedded orchestrator Tcl — the TMM-sim framework bundled into the binary.
//!
//! The pinned `bigip-irule-testing` checkout supplies the simulator scripts.
//! Materialise them alongside the local registry tables so Tcl siblings can
//! resolve each other via `[file dirname [info script]]`.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Include a simulator script from the pinned checkout fetched by
/// `make ensure-bigip-control-rs`.
macro_rules! simulator_script {
    ($name:literal) => {
        (
            $name,
            include_str!(concat!("../../.deps/bigip-irule-testing/tcl/", $name)),
        )
    };
}

const BUNDLE: &[(&str, &str)] = &[
    simulator_script!("compat84.tcl"),
    simulator_script!("xxhash.tcl"),
    simulator_script!("state_layers.tcl"),
    simulator_script!("sessiondb.tcl"),
    simulator_script!("tmm_shim.tcl"),
    simulator_script!("regex_compat.tcl"),
    simulator_script!("timer_replay.tcl"),
    simulator_script!("expr_ops.tcl"),
    simulator_script!("profiler.tcl"),
    simulator_script!("command_mocks.tcl"),
    simulator_script!("itest_core.tcl"),
    simulator_script!("orchestrator.tcl"),
    simulator_script!("_registry_data.tcl"),
    simulator_script!("scf_loader.tcl"),
    simulator_script!("harness.tcl"),
    ("_event_data.tcl", include_str!("../data/_event_data.tcl")),
    ("_mock_stubs.tcl", include_str!("../data/_mock_stubs.tcl")),
    (
        "_expr_prefixes.tcl",
        include_str!("../data/_expr_prefixes.tcl"),
    ),
];

/// A temporary directory holding the materialised orchestrator framework. The
/// directory (and its contents) are removed when this handle is dropped.
pub struct EmbeddedLib {
    dir: PathBuf,
}

impl EmbeddedLib {
    /// Write the bundled framework to a fresh temp directory.
    ///
    /// # Errors
    /// Any filesystem error creating the directory or writing a file.
    pub fn materialise() -> io::Result<Self> {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("tcl-irule-test-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        for (name, contents) in BUNDLE {
            std::fs::write(dir.join(name), contents)?;
        }
        Ok(Self { dir })
    }

    /// The directory holding `orchestrator.tcl` — pass to [`crate::LiveSession::new`].
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.dir
    }
}

impl Drop for EmbeddedLib {
    fn drop(&mut self) {
        // Best-effort cleanup; a leftover temp dir is harmless.
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn materialise_writes_orchestrator() {
        let lib = EmbeddedLib::materialise().expect("materialise");
        assert!(lib.path().join("orchestrator.tcl").is_file());
        assert!(lib.path().join("_registry_data.tcl").is_file());
        let dir = lib.path().to_path_buf();
        drop(lib);
        assert!(!dir.exists(), "temp dir removed on drop");
    }

    /// Guard the embedded framework `.tcl` files against a syntax regression
    /// (the issue-192 `_fakecmp_hash` edit adds an IPv6-aware helper): every
    /// top-level command must be complete — balanced braces / quotes — per the
    /// project's own segmenter.
    #[test]
    fn smoke_bundled_tcl_has_balanced_top_level_commands() {
        for (name, src) in BUNDLE {
            let cmds = tcl_compiler::segmenter::segment_commands(src);
            assert!(
                cmds.iter().all(|c| !c.is_partial),
                "{name} has an unbalanced / partial top-level command (syntax error)"
            );
        }
        // The fakeCMP helper the fix introduces is present in the orchestrator.
        let orch = BUNDLE
            .iter()
            .find(|(n, _)| *n == "orchestrator.tcl")
            .map(|(_, s)| *s)
            .expect("orchestrator bundled");
        assert!(orch.contains("_fakecmp_addr_parts"));
    }

    /// The "missing file" guidance every framework file prints has to name a
    /// command that exists. Python was retired from this repository, so the
    /// old `python -m tooling.irule_test.codegen_*` lines named nothing at
    /// all. `cargo xtask gen-irule-test-data` is the real generator and it
    /// writes the registry projections. No generator
    /// produces `_registry_data.tcl`, which is hand-maintained (see
    /// `docs/design/contracts/irule-test-framework.md` § *Decision rules*),
    /// so its message must say "restore it", not offer a regeneration
    /// command.
    #[test]
    fn missing_file_guidance_names_a_real_command() {
        let bundled = |name: &str| {
            let Some((_, src)) = BUNDLE.iter().find(|(n, _)| *n == name) else {
                panic!("{name} bundled")
            };
            *src
        };
        for (name, src) in BUNDLE {
            assert!(
                !src.contains("python"),
                "{name} still points at a retired Python entry point"
            );
        }
        let orch = bundled("orchestrator.tcl");
        assert!(
            orch.contains(
                "Missing generated file _event_data.tcl -- run: cargo xtask gen-irule-test-data"
            ),
            "orchestrator.tcl must name the real generator: {}",
            orch.lines()
                .find(|l| l.contains("Missing generated file"))
                .unwrap_or("<no message>")
        );
        let shim = bundled("tmm_shim.tcl");
        let message = shim
            .lines()
            .find(|l| l.contains("_registry_data.tcl") && l.contains("error"))
            .unwrap_or("<no message>");
        assert!(
            message.contains("hand-maintained"),
            "tmm_shim.tcl must say _registry_data.tcl is hand-maintained: {message}"
        );
        assert!(
            !message.contains("run:"),
            "tmm_shim.tcl must not offer a regeneration command for a hand-maintained file: {message}"
        );
    }

    /// The simulator is a deliberate non-Rust loader carve-out. Keep its
    /// header recogniser narrow and explicitly tied to the canonical Rust
    /// boundary owner; this fails when either side is silently changed.
    #[test]
    fn itest_core_when_loader_contract() {
        let core = BUNDLE
            .iter()
            .find(|(n, _)| *n == "itest_core.tcl")
            .map(|(_, s)| *s)
            .expect("itest core bundled");
        assert!(core.contains("Rust consumers must use `tcl-irules::when_blocks`"));
        assert!(core.contains("when\\s+([A-Z_][A-Z0-9_]*)"));
        assert!(core.contains("Find the body (brace-balanced)"));
    }
}
