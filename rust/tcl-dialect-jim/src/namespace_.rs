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

//! Jim namespace command.

use tcl_dialect::model::SpecSurface;
use tcl_dialect::surface;
use tcl_registry::prelude::*;

// Jim's loaded helper compares `create` exactly and forwards only the
// original scripted factory's literal string-prefix option. The mutable
// helper/factory binding supplies no C ensemble configuration or compiler fact.
const JIM_ENSEMBLE_OPTIONS: &[OptionSpec] = &[OptionSpec {
    name: "-automap",
    value: OptionValue::value("prefix"),
    detail: "Literal target command-name prefix concatenated with each requested subcommand; defaults to the current namespace followed by ::.",
    surface: None,
    effect: None,
    aliases: &[],
    lifecycle: Lifecycle::UNSPECIFIED,
    min_abbrev: Some(8),
}];

const JIM_ENSEMBLE_OP_VALUES: &[ArgValue] = &[ArgValue {
    value: "create",
    detail: "Create a scripted ensemble procedure for the current namespace.",
    ..ArgValue::DEFAULT
}];

const JIM_ENSEMBLE_SUB_SUBCOMMANDS: &[SubSubCommand] = &[SubSubCommand {
    name: "create",
    detail: "Create a scripted ensemble procedure for the current namespace.",
    synopsis: "namespace ensemble create ?-automap prefix?",
    options: Some(JIM_ENSEMBLE_OPTIONS),
    ..SubSubCommand::DEFAULT
}];

pub fn jim_spec() -> CommandSpec {
    static SUBCOMMANDS_JIM: std::sync::OnceLock<Box<[SubCommand]>> = std::sync::OnceLock::new();
    let mut command = tcl_dialect_tcl::jim_base::namespace();
    // Jim's namespace extension has no C namespace compiler worker.
    command.native_compilation = None;
    command.surface = Some(surface![SpecSurface::core_in(
        tcl_dialect::model::Family::Jim,
        &[("0.84", None)]
    )]);
    command.subcommands = SUBCOMMANDS_JIM
        .get_or_init(|| {
            let mut subcommands: Vec<_> = command
                .subcommands
                .iter()
                .filter(|sub| {
                    tcl_native_model::native_jim_lookup::namespace_subcommand_declarations()
                        .iter()
                        .any(|entry| entry.name() == sub.name)
                })
                .cloned()
                .collect();
            for subcommand in &mut subcommands {
                if matches!(
                    subcommand.name,
                    "code" | "delete" | "ensemble" | "import" | "inscope" | "origin" | "which"
                ) {
                    subcommand.min_abbrev = Some(
                        u8::try_from(subcommand.name.len()).expect("namespace subcommand length"),
                    );
                }
                if subcommand.name == "ensemble" {
                    *subcommand = SubCommand {
                        name: "ensemble",
                        arity: Arity::at_least(1),
                        detail: "Creates a scripted ensemble procedure for the current namespace.",
                        synopsis: "namespace ensemble create ?-automap prefix?",
                        min_abbrev: Some(8),
                        prefix_matching: tcl_registry::abbrev::PrefixMatching::Strict,
                        options: JIM_ENSEMBLE_OPTIONS,
                        arg_values: &[(0, JIM_ENSEMBLE_OP_VALUES)],
                        closed_value_args: &[0],
                        sub_subcommands: JIM_ENSEMBLE_SUB_SUBCOMMANDS,
                        // This schema describes the original source library.
                        // Current helper/factory resolution is independent;
                        // do not inherit C publication/effect/compiler facts.
                        ..SubCommand::DEFAULT
                    };
                }
                if subcommand.name == "export" {
                    subcommand.options = &[];
                    subcommand.state_transitions = tcl_registry::knowledge::Knowledge::Unknown;
                }
            }
            subcommands.push(SubCommand {
                name: "canonical",
                arity: Arity::new(0, 2),
                synopsis: "namespace canonical ?namespace? ?name?",
                ..SubCommand::DEFAULT
            });
            subcommands.into_boxed_slice()
        })
        .as_ref();
    command
}
