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

use std::sync::Arc;

use tcl_names::command::AllocationIncarnation;
use tcl_names::command::BindingKind;

use tcl_compiler::naming::normalise_qualified_name as nqn;

use tcl_registry::CommandRegistry;

mod cfg_lattice;
mod evaluated_bodies;
mod module_bindings;
mod mutation_summary;
mod source_walk;
use tcl_compiler::command_binding::*;
use tcl_compiler::compilation_unit::CompilationUnit;

fn analyse(src: &str) -> (CompilationUnit, CommandRegistry) {
    let reg = CommandRegistry::build_default()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    let cu = CompilationUnit::build_for(src, reg.facts(), false);
    (cu, reg)
}

fn source_proof(
    source: &str,
    head: &str,
    dialect: tcl_native_model::InvocationDialect,
) -> SourceInvocationBinding {
    let registry = CommandRegistry::build_default();
    let binding = SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::default(),
        registry.facts(),
        SourceAnalysisOptions {
            invocation_dialect: Some(dialect),
            native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
            ..SourceAnalysisOptions::default()
        },
    );
    binding.invocation_at_source(head, u32::try_from(source.rfind(head).unwrap()).unwrap())
}

fn allocation_source(source: &str) -> SourceCommandBindings {
    SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::default(),
        CommandRegistry::build_default().facts(),
        SourceAnalysisOptions {
            native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
            invocation_dialect: Some(tcl_native_model::InvocationDialect::for_version(
                tcl_dialect::TclVersion::V8_6,
            )),
            ..SourceAnalysisOptions::default()
        },
    )
}

/// The invocation a bare call to `head` appended after `source` resolves to.
fn probe(source: &str, head: &str) -> SourceInvocationBinding {
    let full = format!("{source}\n{head}");
    let offset = u32::try_from(full.rfind(head).unwrap()).unwrap();
    allocation_source(&full).invocation_at_source(head, offset)
}

/// Whether a call to `head` appended after `source` may select `command`
/// (compared without the leading `::`).
fn resolves_to(source: &str, head: &str, command: &str) -> bool {
    let wanted = command.trim_start_matches("::");
    let proof = probe(source, head);
    proof
        .targets
        .iter()
        .chain(proof.execution_targets())
        .any(|target| target.command.trim_start_matches("::") == wanted)
}

/// Whether an untouched builtin called after `source` is no longer proved.
fn untouched_builtin_unproved(source: &str) -> bool {
    probe(source, "llength").proved_target().is_none()
}

/// The module's command-trust summary for `source`.
fn mutations(source: &str) -> ModuleCommandMutations {
    let (cu, reg) = analyse(source);
    scan_module_command_mutations(&cu.ir_module, reg.facts())
}
