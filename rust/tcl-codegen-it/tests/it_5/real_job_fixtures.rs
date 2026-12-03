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

//! Offline compiler coverage for verbatim, licensed Tcl programs that perform
//! real jobs. Fixture provenance and complete upstream licence texts live in
//! `fixtures/real_jobs/README.md`.

use tcl_codegen::codegen::wasm::{WasmCompileOptions, compile_wasm};
use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_compiler::lowering::lower_to_ir;
use tcl_registry::model::ingress::static_context_for;

const SQAWK_ASSEMBLE: &str =
    include_str!("../../../tcl-compiler/tests/fixtures/real_jobs/sqawk/assemble.tcl");
const ODO_CHECKSUM: &str =
    include_str!("../../../tcl-compiler/tests/fixtures/real_jobs/odo-miner/checksum.tcl");

struct Fixture {
    name: &'static str,
    source: &'static str,
}

const FIXTURES: &[Fixture] = &[
    Fixture {
        name: "Sqawk tools/assemble.tcl",
        source: SQAWK_ASSEMBLE,
    },
    Fixture {
        name: "Odo miner src/miner/checksum.tcl",
        source: ODO_CHECKSUM,
    },
];

#[test]
fn real_jobs_lower_and_keep_semantics_around_boundary_regions() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let registry = static_context_for("tcl8.6").commands();

    for fixture in FIXTURES {
        // Exercise the public lowering API independently of CompilationUnit so
        // a unit-builder shortcut cannot hide a source-parser failure.
        let ir = lower_to_ir(fixture.source, registry.facts());
        assert!(
            ir.top_level.statements.len() > 1,
            "{} should remain a multi-statement real program",
            fixture.name,
        );

        let unit =
            CompilationUnit::build_for_dialect(fixture.source, registry.facts(), false, "tcl8.6");
        assert_eq!(
            unit.top_level.semantic_facts.metadata_context(),
            Some(static_context_for("tcl8.6").context()),
            "{} must retain the explicitly selected profile",
            fixture.name,
        );
        assert!(unit.top_level.semantic_facts.context().is_none());
        assert!(std::ptr::eq(
            unit.top_level.semantic_facts.metadata_context().unwrap(),
            unit.top_level
                .source_metadata_input()
                .unwrap()
                .availability_context(),
        ));

        // A boundary region is either a structured control region with real
        // executable edges or one of the remaining opaque compatibility
        // barriers (an inlined `uplevel`/`eval` body, a `dict for` cursor).
        let mixed_region = unit.all_body_function_units().find(|function| {
            let executable = function.semantic_facts.executable();
            executable.function().is_some()
                && (executable.structured_regions().next().is_some()
                    || executable.opaque_regions().next().is_some())
                && (executable.invocations().next().is_some()
                    || executable.lowered_operations().next().is_some())
        });
        let mixed_region = mixed_region.unwrap_or_else(|| {
            panic!(
                "{} should retain ordinary semantic operations on at least one side of a boundary region",
                fixture.name,
            )
        });
        let executable = mixed_region.semantic_facts.executable();
        let boundaries =
            executable.structured_regions().count() + executable.opaque_regions().count();
        assert!(
            executable.completion_inputs().count() > boundaries,
            "{} must not turn the whole mixed function into one decline",
            fixture.name,
        );
    }
}

#[test]
fn real_jobs_compile_with_the_canonical_wasm_api() {
    crate::install_surfaces();
    let registry = static_context_for("tcl8.6").commands();

    for fixture in FIXTURES {
        let unit =
            CompilationUnit::build_for_dialect(fixture.source, registry.facts(), false, "tcl8.6");
        let mut wasm = compile_wasm(&unit, registry.facts(), WasmCompileOptions::hosted());
        let bytes = wasm.to_bytes();

        // `WasmModule::to_bytes` is the library's validated binary encoder;
        // pin both mandatory preamble fields and a real exported entry point,
        // rather than relying on a command-line validator being installed.
        assert_eq!(
            bytes.get(..8),
            Some(&[0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00][..]),
            "{} did not produce a WebAssembly 1 module",
            fixture.name,
        );
        assert!(
            wasm.to_wat().contains(r#"(export "::top")"#),
            "{} should export the compiled top-level entry",
            fixture.name,
        );
    }
}
