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

//! Moved from `tcl-compiler/src/command_binding/named_manufacture.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_dialect::TclVersion;
//
//
//
//

fn analyse(
    source: &str,
    version: TclVersion,
) -> tcl_compiler::command_binding::SourceCommandBindings {
    analyse_with_compilation(
        source,
        version,
        tcl_compiler::environment_ingress::authoring_native_compilation(),
    )
}

fn analyse_with_compilation(
    source: &str,
    version: TclVersion,
    compilation: tcl_registry::native_compilation::NativeCompilationContext,
) -> tcl_compiler::command_binding::SourceCommandBindings {
    let dialect = tcl_native_model::InvocationDialect::for_version(version);
    let registry =
        tcl_registry::model::ingress::static_context_for(version.dialect_profile_name()).commands();
    tcl_compiler::command_binding::SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar),
        registry.facts(),
        tcl_compiler::command_binding::SourceAnalysisOptions {
            invocation_dialect: Some(dialect),
            native_compilation: compilation,
            ..Default::default()
        },
    )
}

#[test]
fn original_named_manufacture_result_retains_opaque_units_without_a_written_word() {
    crate::install_surfaces();
    // Implementation contract: naming.tcloo.original-named-manufacture-cell-transfer
    // docs/design/analysis/name-resolution-proofs/tcloo-original-named-manufacture-cell-transfer.md
    for version in [TclVersion::V8_6, TclVersion::V9_0, TclVersion::V9_1] {
        let source = r"oo::class create C {method pick {} {return body}}; set held [C create object\uD800]; $held pick";
        let bindings = analyse(source, version);
        let offset = u32::try_from(source.find("$held pick").unwrap()).unwrap();
        let point = bindings.invocation_at_source("$held", offset);
        let name = point
            .original_retained_written_name_input(0)
            .expect("held actual constructor full-name result");
        assert!(name.original_word_key().is_none());
        assert_eq!(name.bytes(), b"::object\xed\xa0\x80", "{version:?}");
        assert!(
            point.named_object_instance_at_dispatch().is_some(),
            "{version:?}"
        );
        assert!(
            bindings.original_completed_command_world().is_some(),
            "{version:?}"
        );
    }
}

#[test]
fn original_named_manufacture_result_does_not_close_an_unknown_setter_mode() {
    crate::install_surfaces();
    // Implementation contract: naming.tcloo.original-named-manufacture-cell-transfer
    // docs/design/analysis/name-resolution-proofs/tcloo-original-named-manufacture-cell-transfer.md
    for version in [TclVersion::V8_6, TclVersion::V9_0, TclVersion::V9_1] {
        let source = r"oo::class create C {method pick {} {return body}}; set held [C create object\uD800]; $held pick";
        let mut compilation = tcl_compiler::environment_ingress::authoring_native_compilation();
        compilation.mode = tcl_registry::native_compilation::NativeCompilationMode::Unknown;
        let bindings = analyse_with_compilation(source, version, compilation);
        let offset = u32::try_from(source.find("$held pick").unwrap()).unwrap();
        let point = bindings.invocation_at_source("$held", offset);
        assert!(
            point.original_retained_written_name_input(0).is_none(),
            "{version:?}"
        );
        assert!(
            point.named_object_instance_at_dispatch().is_none(),
            "{version:?}"
        );
        assert!(
            bindings.original_completed_command_world().is_none(),
            "{version:?}"
        );
    }
}

#[test]
fn original_named_manufacture_result_survives_a_genuine_called_scalar_frame() {
    crate::install_surfaces();
    // Implementation contract: naming.tcloo.original-named-manufacture-cell-transfer
    // docs/design/analysis/name-resolution-proofs/tcloo-original-named-manufacture-cell-transfer.md
    for version in [TclVersion::V8_6, TclVersion::V9_0, TclVersion::V9_1] {
        let source = r"oo::class create C {method pick {} {return body}}; proc make {} {set held [C create object\uD800]; $held pick}; make";
        let bindings = analyse(source, version);
        let offset = u32::try_from(source.find("$held pick").unwrap()).unwrap();
        let point = bindings.invocation_at_source("$held", offset);
        let name = point
            .original_retained_written_name_input(0)
            .expect("constructor result retained in the actual called scalar frame");
        assert!(name.original_word_key().is_none());
        assert_eq!(name.bytes(), b"::object\xed\xa0\x80", "{version:?}");
        assert!(
            point.named_object_instance_at_dispatch().is_some(),
            "{version:?}"
        );
        assert!(
            bindings.original_completed_command_world().is_some(),
            "{version:?}"
        );
    }
}

#[test]
fn original_named_manufacture_declines_occupied_unknown_and_failed_construction() {
    crate::install_surfaces();
    // Implementation contract: naming.tcloo.original-named-manufacture-cell-transfer
    // docs/design/analysis/name-resolution-proofs/tcloo-original-named-manufacture-cell-transfer.md
    for version in [TclVersion::V8_6, TclVersion::V9_0, TclVersion::V9_1] {
        for source in [
            "proc object {} {}; oo::class create C {}; C create object; object pick",
            "oo::class create C {}; C create $unknown; object pick",
            "oo::class create C {constructor {} {error BOOM}}; C create object; object pick",
            "oo::class create C {filter unresolved; method pick {} {return body}}; C create object; object pick",
        ] {
            let bindings = analyse(source, version);
            assert!(
                bindings.original_completed_command_world().is_none(),
                "{version:?}: {source}"
            );
            let offset = u32::try_from(source.rfind("object pick").unwrap()).unwrap();
            assert!(
                bindings
                    .invocation_at_source("object", offset)
                    .named_object_instance_at_dispatch()
                    .is_none(),
                "{version:?}: {source}"
            );
        }
    }
}

#[test]
fn original_named_manufacture_keeps_the_canonical_cell_and_complete_receiver_call() {
    crate::install_surfaces();
    // Implementation contract: naming.tcloo.original-named-manufacture-cell-transfer
    // docs/design/analysis/name-resolution-proofs/tcloo-original-named-manufacture-cell-transfer.md
    for version in [TclVersion::V8_6, TclVersion::V9_0, TclVersion::V9_1] {
        for (name, method, _expected) in [
            ("object", "pick", b"object".as_slice()),
            (
                r"object\uD800",
                r"m\uD800",
                b"object\xed\xa0\x80".as_slice(),
            ),
        ] {
            let class = format!("oo::class create C {{method {method} {{}} {{return body}}}}");
            let manufacture = format!("{class}\nC create {name}");
            let complete = format!("{manufacture}\n{name} {method}\n");
            for (phase, source) in [
                ("class", class.as_str()),
                ("manufacture", manufacture.as_str()),
                ("call", complete.as_str()),
            ] {
                assert!(
                    analyse(source, version)
                        .original_completed_command_world()
                        .is_some(),
                    "{version:?} phase={phase}: {source}"
                );
            }
            let bindings = analyse(&complete, version);
            let offset =
                u32::try_from(complete.rfind(&format!("{name} {method}")).unwrap()).unwrap();
            let point = bindings.invocation_at_source(name, offset);
            let receiver = point
                .named_object_instance_at_dispatch()
                .expect("actual installed source instance");
            assert_eq!(
                receiver.allocation().site.offset,
                u32::try_from(complete.find("C create").unwrap()).unwrap()
            );
        }
    }
}
