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

use super::*;

#[test]
fn runtime_targets_leave_unentered_procedure_bodies_in_original_source() {
    crate::install_surfaces();
    for environment in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let profile =
            tcl_registry::model::ingress::resolve_environment(environment).analyser_profile();
        let service = BytecodeCompileService::for_profile(profile);
        let source =
            tcl_runtime_api::SourceImage::native(&b"proc child {} {\"}; set marker ENTERED"[..]);
        let namespace = tcl_runtime_api::ByteNamespacePath::root();
        for plain in [false, true] {
            let target = ScriptCompileTargetBytes {
                source: &source,
                namespace: &namespace,
            };
            let script = if plain {
                service.compile_plain_script_bytes_for_profile(target, profile)
            } else {
                service.compile_script_bytes_for_profile(target, profile)
            }
            .expect("unentered malformed child does not invalidate entered script");
            assert!(script.procedures.is_empty(), "{environment}");
            assert!(script.procedure_provenance.is_empty());
            assert_eq!(script.source, source, "{environment} original image");
            assert!(
                script.top_level.instructions.iter().any(|instruction| {
                    instruction.source_cmd_text.bytes() == b"proc child {} {\"}"
                }),
                "{environment} original declaration invocation"
            );
            let procedure = service
                .compile_procedure_bytes_for_profile(
                    ProcedureCompileTargetBytes {
                        source: &source,
                        parameters: &[],
                        namespace: &namespace,
                    },
                    profile,
                    if plain {
                        ProcedureDispatch::Plain
                    } else {
                        ProcedureDispatch::Optimised
                    },
                )
                .expect("entered procedure leaves nested body lazy");
            assert!(procedure.procedures.is_empty(), "{environment}");
            assert!(procedure.procedure_provenance.is_empty());
            assert_eq!(procedure.source, source);
        }
        let unicode = service
            .compile_script_for_profile(
                ScriptCompileTarget {
                    source: "proc child {} {\"}; set marker ENTERED",
                    namespace: "",
                    evaluation: CommandEvaluation::Compiled,
                },
                profile,
            )
            .expect("Unicode target uses the same entered-source policy");
        assert!(unicode.procedures.is_empty());
    }
}

#[test]
fn explicit_whole_module_artifact_keeps_procedure_inventory() {
    crate::install_surfaces();
    let source = "proc child {} {return KEPT}; set marker ENTERED";
    let module = BytecodeCompileService::default().compile(source).unwrap();
    assert!(fixture_id_if_present(&module.procedures, "::child").is_some());
    assert_eq!(
        module.procedure_provenance[&fixture_id(&module.procedures, "::child")].body,
        "return KEPT"
    );
}

#[test]
fn entered_source_scope_excludes_deferred_bodies_before_cfg_preparation() {
    crate::install_surfaces();
    // A runtime script target compiles only the entered source: the nested
    // `proc child` (and the `grand` it would define) stay original source for
    // runtime activation. The whole-module compile of the same text keeps
    // `::child` in its procedure inventory.
    let source = "proc child {} {proc grand {} {puts NEVER}; return KEPT}; set marker ENTERED";
    let profile = tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
    let service = BytecodeCompileService::for_profile(profile);
    let entered = service
        .compile_script_for_profile(
            ScriptCompileTarget {
                source,
                namespace: "",
                evaluation: CommandEvaluation::Compiled,
            },
            profile,
        )
        .expect("entered script compiles");
    assert!(entered.procedures.is_empty());
    assert!(entered.procedure_provenance.is_empty());
    assert!(entered.top_level.instructions.iter().any(|instruction| {
        let text = instruction.source_cmd_text.bytes();
        text.starts_with(b"proc child") && text.windows(10).any(|w| w == b"puts NEVER")
    }));
    let whole = service.compile_for_profile(source, profile).unwrap();
    assert!(fixture_id_if_present(&whole.procedures, "::child").is_some());
}
