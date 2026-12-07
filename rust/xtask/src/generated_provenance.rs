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

//! Check that whole-file generated headers name outputs with reachable checks.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::process::{Command, ExitCode};

use anyhow::{Context, Result, bail};

use crate::util::repo_root;

const BIGIP_MODEL: &str = "'gen-bigip-model --check'";
const BIGIP_REFERENCE_EDGES: &str = "'gen-bigip-reference-edges --check'";
const EQUIVALENCE: &str = "'gen-equivalence-packs --check'";
const RELEASE_FACTS: &str = "'release-facts --check'";
const POSIX: &str = "check-posix-tables";
const IRULE_EVENT_CATEGORIES: &str = "'gen-irule-event-categories --check'";

const REGISTERED: &[(&str, &str)] = &[
    (
        "rust/tcl-bigip-schema/src/bigip/analytics_report_reference_edges.rs",
        BIGIP_REFERENCE_EDGES,
    ),
    (
        "rust/tcl-bigip-schema/src/bigip/model_dispatch.rs",
        BIGIP_MODEL,
    ),
    (
        "rust/tcl-bigip-schema/src/bigip/listener_reference_edges.rs",
        BIGIP_REFERENCE_EDGES,
    ),
    (
        "rust/tcl-bigip-schema/src/bigip/monitor_reference_edges.rs",
        BIGIP_REFERENCE_EDGES,
    ),
    (
        "rust/tcl-bigip-schema/src/bigip/object_property_reference_edges.rs",
        BIGIP_REFERENCE_EDGES,
    ),
    (
        "rust/tcl-bigip-schema/src/bigip/persistence_reference_edges.rs",
        BIGIP_REFERENCE_EDGES,
    ),
    (
        "rust/tcl-bigip-schema/src/bigip/profile_reference_edges.rs",
        BIGIP_REFERENCE_EDGES,
    ),
    (
        "rust/tcl-bigip-schema/src/bigip/route_domain_reference_edges.rs",
        BIGIP_REFERENCE_EDGES,
    ),
    (
        "rust/tcl-bigip-schema/src/bigip/snat_reference_edges.rs",
        BIGIP_REFERENCE_EDGES,
    ),
    (
        "rust/tcl-bigip-schema/src/bigip/traffic_group_reference_edges.rs",
        BIGIP_REFERENCE_EDGES,
    ),
    (
        "rust/tcl-bigip-schema/src/bigip/virtual_server_reference_edges.rs",
        BIGIP_REFERENCE_EDGES,
    ),
    (
        "rust/tcl-bigip-schema/src/bigip/wideip_reference_edges.rs",
        BIGIP_REFERENCE_EDGES,
    ),
    ("rust/tcl-bigip/src/model/gen/apm.rs", BIGIP_MODEL),
    ("rust/tcl-bigip/src/model/gen/auth.rs", BIGIP_MODEL),
    ("rust/tcl-bigip/src/model/gen/canon.rs", BIGIP_MODEL),
    ("rust/tcl-bigip/src/model/gen/cm.rs", BIGIP_MODEL),
    ("rust/tcl-bigip/src/model/gen/dispatch.rs", BIGIP_MODEL),
    ("rust/tcl-bigip/src/model/gen/gtm.rs", BIGIP_MODEL),
    ("rust/tcl-bigip/src/model/gen/ltm.rs", BIGIP_MODEL),
    ("rust/tcl-bigip/src/model/gen/mod.rs", BIGIP_MODEL),
    ("rust/tcl-bigip/src/model/gen/net.rs", BIGIP_MODEL),
    ("rust/tcl-bigip/src/model/gen/object.rs", BIGIP_MODEL),
    ("rust/tcl-bigip/src/model/gen/parsers.rs", BIGIP_MODEL),
    ("rust/tcl-bigip/src/model/gen/pem.rs", BIGIP_MODEL),
    ("rust/tcl-bigip/src/model/gen/security.rs", BIGIP_MODEL),
    ("rust/tcl-bigip/src/model/gen/sys.rs", BIGIP_MODEL),
    (
        "rust/tcl-dialect/src/generated_release_facts.rs",
        RELEASE_FACTS,
    ),
    (
        "rust/tcl-dialect/src/generated_release_policy.rs",
        RELEASE_FACTS,
    ),
    (
        "rust/tcl-dialect/src/model/generated_precedence.rs",
        RELEASE_FACTS,
    ),
    (
        "rust/tcl-lib-irules/src/event_facts.rs",
        IRULE_EVENT_CATEGORIES,
    ),
    ("rust/tcl-platform/src/posix/tables.rs", POSIX),
    (
        "rust/tcl-spectcl/equivalence/equivalent_f5_irules.tclspec",
        EQUIVALENCE,
    ),
    (
        "rust/tcl-spectcl/equivalence/equivalent_tcl8_6.tclspec",
        EQUIVALENCE,
    ),
];

// The historical reference table still contains rows without reconciled provenance.
const HISTORICAL: &[&str] = &["rust/tcl-bigip-schema/src/bigip/references.rs"];

fn header(text: &str) -> bool {
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        let Some(comment) = ["//", "#", ";", "<!--", "/*", "*"]
            .into_iter()
            .find_map(|prefix| line.strip_prefix(prefix))
        else {
            return false;
        };
        if let Some(after) = comment.trim_start().strip_prefix("@generated")
            && (after.is_empty() || after.starts_with(char::is_whitespace))
        {
            return true;
        }
    }
    false
}

fn generated_paths(root: &Path) -> Result<BTreeSet<String>> {
    let output = Command::new("git")
        .current_dir(root)
        .args([
            "grep",
            "--name-only",
            "-z",
            "-I",
            "-m1",
            "-E",
            r"^[[:space:]]*(//|#|;|<!--|/\*|\*)[[:space:]]*@generated([[:space:]]|$)",
        ])
        .output()
        .context("find tracked generated headers")?;
    if !matches!(output.status.code(), Some(0 | 1)) {
        bail!(
            "git grep failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let candidates = String::from_utf8(output.stdout).context("generated paths must be UTF-8")?;
    let mut paths = BTreeSet::new();
    for path in candidates.split('\0').filter(|path| !path.is_empty()) {
        let text = fs::read_to_string(root.join(path)).with_context(|| path.to_owned())?;
        if header(&text) {
            paths.insert(path.to_owned());
        }
    }
    Ok(paths)
}

pub(crate) fn run(strict: bool) -> Result<ExitCode> {
    let root = repo_root();
    let mut paths = generated_paths(&root)?;
    let makefile = fs::read_to_string(root.join("Makefile"))?;
    let xtask_check = makefile
        .lines()
        .find_map(|line| line.strip_prefix("xtask-check: "))
        .context("xtask-check target is missing")?;
    let prerequisites: BTreeSet<_> = xtask_check.split_whitespace().collect();
    let batch: BTreeSet<_> = makefile
        .lines()
        .skip_while(|line| !line.starts_with("XTASK_GATES := "))
        .skip(1)
        .take_while(|line| line.starts_with('\t'))
        .map(|line| line.trim().trim_end_matches('\\').trim())
        .collect();
    let mut failed = false;
    for &(path, check) in REGISTERED {
        if !paths.remove(path) {
            eprintln!("generated-provenance: stale generator registration for {path}");
            failed = true;
        }
        let reachable = if check == POSIX {
            prerequisites.contains(POSIX)
                && makefile.contains("scripts/codegen/posix_tables.py --check")
        } else {
            batch.contains(check) && prerequisites.contains("xtask-gates")
        };
        if !reachable {
            eprintln!("generated-provenance: {path} check {check} is not in xtask-check");
            failed = true;
        }
    }
    for path in HISTORICAL {
        if !paths.remove(*path) {
            eprintln!("generated-provenance: remove stale historical entry for {path}");
            failed = true;
        } else if strict {
            eprintln!("generated-provenance: historical output lacks its generator: {path}");
            failed = true;
        }
    }
    for path in paths {
        eprintln!("generated-provenance: no generator check registered for {path}");
        failed = true;
    }
    if failed {
        Ok(ExitCode::FAILURE)
    } else {
        println!(
            "generated-provenance: {} registered outputs, {} historical outputs pending",
            REGISTERED.len(),
            HISTORICAL.len(),
        );
        Ok(ExitCode::SUCCESS)
    }
}
