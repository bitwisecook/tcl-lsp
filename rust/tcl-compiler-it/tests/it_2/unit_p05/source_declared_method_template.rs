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

//! Moved from `tcl-compiler/src/command_binding/source_declared_method_template.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_diagnostics::analyser::types::AnalysisResult;
// p05-parent-use
// p05-parent-use
// p05-parent-use
use std::sync::Arc;
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
use tcl_binding::command_binding::*;
use tcl_diagnostics::analyser::state::Analyser;
fn context_registry(
    template: &OriginalDeclaredSelfMethodTemplate,
) -> Arc<tcl_registry::model::ContextRegistry> {
    template
        .lexical_context()
        .resolved_input()
        .context_registry()
}

/// The whole command whose head is at `offset`, segmented from the
/// innermost braced body that contains it.
fn command_at(source: &str, offset: usize) -> Option<tcl_source::segment::SegmentedCommand> {
    let start = source[..offset].rfind('{')? + 1;
    let mut depth = 0usize;
    let mut end = None;
    for (index, byte) in source.bytes().enumerate().skip(start) {
        match byte {
            b'{' => depth += 1,
            b'}' if depth == 0 => {
                end = Some(index);
                break;
            }
            b'}' => depth -= 1,
            _ => {}
        }
    }
    tcl_source::segment::segment_commands_with_offset_and_config(
        &source[start..end?],
        u32::try_from(start).ok()?,
        tcl_lexer::LexerConfig::default(),
    )
    .into_iter()
    .find(|command| {
        command
            .argv
            .first()
            .is_some_and(|head| head.span.start() as usize == offset)
    })
}

fn query(source: &str, analysis: &AnalysisResult) -> Option<OriginalDeclaredSelfMethodTemplate> {
    let offset = source.rfind("my ")?;
    let command = command_at(source, offset)?;
    tcl_binding::command_binding::original_declared_self_method_template(
        analysis,
        source,
        &command,
        u32::try_from(source.rfind("puts")?).ok()?,
    )
}
#[test]
fn original_declared_self_template_uses_source_mixin_without_entering_a_receiver() {
    crate::install_surfaces();
    // naming.tcloo.original-declared-self-method-caller-template
    // docs/design/analysis/name-resolution-proofs/tcloo-original-declared-self-method-caller-template.md
    let source = "oo::class create M {method pick {name} {upvar name local; set local VALUE}}
oo::class create C {mixin M; constructor {} {my pick name; puts $name}}";
    for dialect in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        let mut analysis = Analyser::new().analyse(source, dialect);
        analysis.all_classes.clear();
        let template = query(source, &analysis).unwrap();
        assert_eq!(
            template.source_method().original_name_input().bytes(),
            b"pick"
        );
        assert_eq!(template.literal_parameter_argument(0), Some((1, "name")));
        assert_ne!(
            template.caller_body().declaration(),
            template.callee_body().declaration()
        );
        let realm = analysis.retained_command_realm().unwrap();
        assert!(
            realm
                .source_bindings_ref()
                .invocation_at_source("", template.call().offset)
                .receiver_self_method_entry(context_registry(&template).commands().facts())
                .is_none()
        );
    }
}
#[test]
fn original_declared_self_template_declines_unknown_relations_shadow_and_foreign_source() {
    crate::install_surfaces();
    // naming.tcloo.original-declared-self-method-caller-template
    // docs/design/analysis/name-resolution-proofs/tcloo-original-declared-self-method-caller-template.md
    for source in [
        "oo::class create C {mixin Missing; constructor {} {my pick name; puts $name}}",
        "oo::class create M {method pick {name} {}}; oo::class create C {mixin M; constructor {} {proc nested {} {my pick name; puts $name}}}",
        "rename ::oo::class {}; proc ::oo::class {args} {}; oo::class create C {method pick {name} {}; constructor {} {my pick name; puts $name}}",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl9.0");
        assert!(query(source, &analysis).is_none(), "{source}");
    }
    let source =
        "oo::class create C {method pick {name} {}; constructor {} {my pick name; puts $name}}";
    let analysis = Analyser::new().analyse(source, "tcl9.0");
    assert!(query(&(source.to_owned() + " "), &analysis).is_none());
}
#[test]
fn original_declared_receiver_traits_keep_caller_names_without_runtime_entry() {
    crate::install_surfaces();
    // naming.tcloo.original-declared-receiver-caller-traits
    // docs/design/analysis/name-resolution-proofs/tcloo-original-declared-receiver-caller-traits.md
    let source = "oo::class create M {method pick {input} {upvar name local; set local VALUE; upvar $input alias; set alias VALUE}}
oo::class create C {mixin M; constructor {} {my pick name; puts $name}}";
    for dialect in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        let analysis = Analyser::new().analyse(source, dialect);
        let template = query(source, &analysis).unwrap();
        let registry = context_registry(&template);
        let script = template.callee_body().source();
        let realm = analysis.retained_command_realm().unwrap();
        let env = tcl_diagnostics::analyser::param_traits::TraitScanEnv {
            surface: tcl_registry::model::DocumentCommandSurface::new(
                registry.commands().facts(),
                None,
            ),
            config: analysis.body_lexer_config.unwrap(),
            identities: realm,
            executed_source: Some(script),
            original_logical_body: None,
        };
        let body = script.try_text().unwrap();
        assert_eq!(
            tcl_diagnostics::analyser::param_traits::caller_frame_literal_targets(body, env)
                .get("name"),
            Some(&true),
            "{dialect}"
        );
        assert!(
            tcl_diagnostics::analyser::param_traits::caller_frame_upvar_params(
                &["input"],
                body,
                env
            )
            .contains("input"),
            "{dialect}"
        );
        let traits =
            tcl_diagnostics::analyser::param_traits::infer_param_traits(&["input"], body, env);
        assert!(
            traits["input"].contains(&tcl_model::procedure::ProcArgTrait::VarWrite),
            "{dialect}"
        );
        let source_bindings = realm.source_bindings_ref();
        let offset = u32::try_from(source.find("upvar").unwrap()).unwrap();
        let binding = source_bindings.invocation_at_source("", offset);
        assert!(
            binding
                .receiver_self_method_entry(registry.commands().facts())
                .is_none()
        );
        assert!(binding.proved_execution_target().is_none());
    }
}

#[test]
fn original_declared_receiver_traits_refuse_shadowed_and_foreign_layouts() {
    crate::install_surfaces();
    // naming.tcloo.original-declared-receiver-caller-traits
    // docs/design/analysis/name-resolution-proofs/tcloo-original-declared-receiver-caller-traits.md
    for prelude in [
        "proc upvar {args} {}\n",
        "trace add execution upvar enter {apply {{args} {}}}\n",
    ] {
        let source = format!(
            "{prelude}oo::class create C {{method pick {{}} {{upvar name local; set local VALUE}}; constructor {{}} {{my pick; puts $name}}}}"
        );
        let analysis = Analyser::new().analyse(&source, "tcl9.0");
        if let Some(template) = query(&source, &analysis) {
            let registry = context_registry(&template);
            let script = template.callee_body().source();
            let env = tcl_diagnostics::analyser::param_traits::TraitScanEnv {
                surface: tcl_registry::model::DocumentCommandSurface::new(
                    registry.commands().facts(),
                    None,
                ),
                config: analysis.body_lexer_config.unwrap(),
                identities: analysis.retained_command_realm().unwrap(),
                executed_source: Some(script),
                original_logical_body: None,
            };
            assert!(
                tcl_diagnostics::analyser::param_traits::caller_frame_literal_targets(
                    script.try_text().unwrap(),
                    env
                )
                .is_empty(),
                "{prelude}"
            );
            assert!(
                tcl_diagnostics::analyser::param_traits::caller_frame_literal_targets(
                    "upvar other local",
                    env
                )
                .is_empty()
            );
        }
    }
}
