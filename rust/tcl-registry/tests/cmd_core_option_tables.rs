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

//! `tcl-cmd-core` resolves options against its own per-release copies of C's
//! tables, and the registry declares the same options per release for the
//! analyser, hover and completion. Each runtime table must name exactly the
//! options the registry declares available under that release (#2125).
//!
//! The tables live in `tcl-cmd-core`, below the registry, so they cannot be
//! derived from it; this test is what keeps the two from drifting.

use tcl_dialect::TclVersion;
use tcl_registry::CommandSpec;
use tcl_registry::model::context::ResolvedContext;
use tcl_registry::model::ingress::{
    resolve_environment, static_context_for, static_document_context_for_profile,
};

const RELEASES: [(&str, TclVersion); 5] = [
    ("tcl8.4", TclVersion::V8_4),
    ("tcl8.5", TclVersion::V8_5),
    ("tcl8.6", TclVersion::V8_6),
    ("tcl9.0", TclVersion::V9_0),
    ("tcl9.1", TclVersion::V9_1),
];

type CoreTable = fn(TclVersion) -> Vec<&'static str>;

/// Every `tcl-cmd-core` option table, keyed by the command words that reach it.
const TABLES: [(&[&str], CoreTable); 19] = [
    (&["lsort"], |r| {
        tcl_cmd_core::lsort::option_names(r).to_vec()
    }),
    (&["lsearch"], |r| {
        tcl_cmd_core::lsearch::option_names(r).to_vec()
    }),
    (&["switch"], |r| {
        tcl_cmd_core::switch::option_names(r).to_vec()
    }),
    (&["regexp"], |_| {
        tcl_cmd_core::regex::regexp_option_names().to_vec()
    }),
    (&["regsub"], |r| {
        tcl_cmd_core::regex::regsub_option_names(r).to_vec()
    }),
    (&["exec"], |r| {
        tcl_cmd_core::platform::exec_option_names(r).to_vec()
    }),
    (&["subst"], |r| {
        tcl_cmd_core::subst::option_names(r).to_vec()
    }),
    (&["clock", "clicks"], |r| clock("clicks", r)),
    (&["clock", "format"], |r| clock("format", r)),
    (&["clock", "scan"], |r| clock("scan", r)),
    (&["clock", "add"], |r| clock("add", r)),
    (&["encoding", "convertfrom"], |r| {
        tcl_cmd_core::encoding::convert_option_names(r).to_vec()
    }),
    (&["encoding", "convertto"], |r| {
        tcl_cmd_core::encoding::convert_option_names(r).to_vec()
    }),
    (&["unicode", "tonfc"], |_| {
        tcl_cmd_core::unicode::NORMALISE_OPTIONS.to_vec()
    }),
    (&["unicode", "tonfd"], |_| {
        tcl_cmd_core::unicode::NORMALISE_OPTIONS.to_vec()
    }),
    (&["unicode", "tonfkc"], |_| {
        tcl_cmd_core::unicode::NORMALISE_OPTIONS.to_vec()
    }),
    (&["unicode", "tonfkd"], |_| {
        tcl_cmd_core::unicode::NORMALISE_OPTIONS.to_vec()
    }),
    (&["namespace", "ensemble", "create"], |r| {
        tcl_cmd_core::ensemble::create_options(r).names().to_vec()
    }),
    (&["namespace", "ensemble", "configure"], |r| {
        tcl_cmd_core::ensemble::config_options(r).names().to_vec()
    }),
];

fn clock(sub: &str, release: TclVersion) -> Vec<&'static str> {
    tcl_cmd_core::clock::option_names(sub, release)
        .unwrap_or_else(|| panic!("clock {sub} has an option table"))
        .to_vec()
}

/// The registry's options for `words` under `environment`, through the same
/// availability gate hover and completion use, or `None` when the command or
/// subcommand itself is not available there.
fn registry_options(environment: &str, words: &[&str]) -> Option<Vec<&'static str>> {
    let context =
        static_document_context_for_profile(resolve_environment(environment).analyser_profile());
    let spec = context.resolve_spec(static_context_for(environment).commands(), words[0])?;
    match words[1..] {
        [] => Some(context.available_option_names(spec)),
        [sub] => {
            let sub = available_subcommand(context, spec, sub)?;
            Some(context.available_sub_option_names(spec, sub))
        }
        [sub, op] => {
            let sub = available_subcommand(context, spec, sub)?;
            let op = sub.resolve_sub_subcommand(op)?;
            let gate = op.surface.or(sub.surface).or(spec.surface);
            Some(
                op.options
                    .unwrap_or(sub.options)
                    .iter()
                    .filter(|opt| context.option_available(opt, gate))
                    .map(|opt| opt.name)
                    .collect(),
            )
        }
        _ => unreachable!("tables are at most three words deep"),
    }
}

fn available_subcommand<'r>(
    context: &ResolvedContext,
    spec: &'r CommandSpec,
    sub: &str,
) -> Option<&'r tcl_registry::SubCommand> {
    context
        .available_subcommands(spec)
        .into_iter()
        .find(|s| s.name == sub)
}

/// One line per option the two sides disagree on.
fn drift(command: &str, environment: &str, core: &[&str], registry: &[&str]) -> Vec<String> {
    let mut lines = Vec::new();
    for name in core.iter().filter(|n| !registry.contains(n)) {
        lines.push(format!(
            "{command} under {environment}: the runtime accepts `{name}`, the registry does not declare it"
        ));
    }
    for name in registry.iter().filter(|n| !core.contains(n)) {
        lines.push(format!(
            "{command} under {environment}: the registry declares `{name}`, the runtime rejects it"
        ));
    }
    lines
}

#[test]
fn cmd_core_option_tables_match_the_registry_per_release() {
    let mut failures = Vec::new();
    for (environment, release) in RELEASES {
        for (words, core) in TABLES {
            // A command or subcommand the release lacks has no options to
            // compare; whether it exists at all is not an option-table question.
            let Some(registry) = registry_options(environment, words) else {
                continue;
            };
            failures.extend(drift(
                &words.join(" "),
                environment,
                &core(release),
                &registry,
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Every table is compared under at least one release, so a renamed command
/// or subcommand cannot silently drop out of the check above.
#[test]
fn every_option_table_reaches_a_registry_spec() {
    for (words, _) in TABLES {
        assert!(
            RELEASES
                .iter()
                .any(|(environment, _)| registry_options(environment, words).is_some()),
            "`{}` resolves under no release",
            words.join(" ")
        );
    }
}
