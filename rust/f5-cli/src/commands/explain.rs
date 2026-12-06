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

//! Load configuration and print the CLI's BIG-IP object explanation.

use std::path::Path;

use f5_explain::explain::{ExplainKind, compute_explain};
use tcl_bigip::parser::BigipConfig;
use tcl_cli_support::{OutputTarget, write_text_output};

/// `f5 explain`.
pub fn run_explain(
    kind: &str,
    target: &str,
    inputs: &[std::path::PathBuf],
    json: bool,
    output: Option<&Path>,
) -> anyhow::Result<u8> {
    // `kind` is clap-validated to "virtual"/"pool"/"auto" (see `cli.rs`), so
    // the parse always succeeds for the non-"auto" case. An unparseable value
    // falls back to `None` (== "auto") rather than an unmatchable hint.
    let kind_hint = if kind == "auto" {
        None
    } else {
        kind.parse::<ExplainKind>().ok()
    };

    // Resolve inputs via the UCS-aware loader, so a `.ucs` — plain or encrypted
    // — is transparently extracted to SCF and parsed just like a `.conf`/`.scf`.
    let opts = crate::cli::PassphraseArgs::default().to_options();
    let configs: Vec<BigipConfig> = tcl_bigip_io::load_paths(inputs, &opts)
        .map_err(|e| anyhow::anyhow!("{e}"))?
        .into_iter()
        .map(|loaded| loaded.config)
        .collect();

    // Use the first config that resolves the target; otherwise the first.
    let Some(first) = configs.first() else {
        anyhow::bail!("no BIG-IP configuration input");
    };
    let facts = tcl_registry::model::ingress::static_context_for("f5-irules")
        .commands()
        .facts();
    let mut chosen = first;
    let mut report = compute_explain(first, target, kind_hint, facts);
    for cfg in &configs {
        let r = compute_explain(cfg, target, kind_hint, facts);
        if r.found() {
            chosen = cfg;
            report = r;
            break;
        }
    }

    let rendered = if json {
        format!("{}\n", tcl_cli_support::ensure_ascii(&report.to_json()?))
    } else {
        let mut text = report.to_text(chosen, kind_hint);
        if !text.ends_with('\n') {
            text.push('\n');
        }
        text
    };

    let target_out = OutputTarget::from_arg(output);
    write_text_output(&target_out, &rendered)?;
    Ok(u8::from(!report.found()))
}

#[cfg(test)]
mod source_event_tests {
    use f5_explain::explain::{ExplainKind, compute_explain};
    use tcl_bigip::model::ModelObject;
    use tcl_bigip::parser::parse_bigip_conf;

    #[test]
    // naming.consumer.original-irules-source-context
    // docs/design/analysis/name-resolution-proofs/original-irules-source-context.md
    fn source_event_report_separates_owned_empty_and_unavailable() {
        crate::install_surfaces();
        let facts = tcl_registry::model::ingress::static_context_for("f5-irules")
            .commands()
            .facts();
        let mut config = parse_bigip_conf(
            "ltm rule /Common/r {}\nltm virtual /Common/v { rules { /Common/r } }\n",
            "Common",
        );
        let cases = [
            ("when $event {}", "(event inventory unavailable)"),
            ("# empty source\n", "(no when blocks)"),
            (
                "when HTTP_REQUEST {}; when CLIENT_ACCEPTED {}",
                "CLIENT_ACCEPTED, HTTP_REQUEST",
            ),
        ];
        for (source, expected) in cases {
            let rule = config
                .objects
                .iter_mut()
                .find_map(|placed| match &mut placed.object {
                    ModelObject::Rule(rule) => Some(rule),
                    _ => None,
                })
                .expect("fixture rule");
            rule.source = source.to_owned();

            let kind = Some(ExplainKind::Virtual);
            let report = compute_explain(&config, "/Common/v", kind, facts);
            assert!(report.found());
            let text = report.to_text(&config, kind);
            assert!(text.contains(&format!("events: {expected}")), "{text}");
        }
    }
}
