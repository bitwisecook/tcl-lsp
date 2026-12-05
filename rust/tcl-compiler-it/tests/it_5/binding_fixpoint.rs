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

//! The binding fixpoint's contract: binding takes proved operands as an
//! input (`SourceCommandBindings::analyse_with_proved`), and the unit build
//! drives the rounds (`CompilationUnit::build_to_binding_fixpoint`).

use std::sync::Arc;

use tcl_binding::command_binding::{ProvedOperands, ProvedValue, SourceCommandBindings};
use tcl_compiler::compilation_unit::{BINDING_FIXPOINT_ROUNDS, CompilationUnit, UnitBuildOptions};
use tcl_lexer::{SourceImage, Span};
use tcl_names::origin::{SourceOriginId, SourceOriginKind};
use tcl_names::variable::VariableExecutionFrame;
use tcl_registry::value_transfer::ExactValue;

fn input() -> tcl_model::input::ResolvedAnalysisInput {
    tcl_diagnostics::analyser::Analyser::new()
        .prepare_analysis_input("tcl8.6")
        .expect("Tcl 8.6 profile")
}

/// Proves one word of one authored document.
struct OneWord {
    image: SourceImage,
    word: Span,
    text: &'static str,
}

impl ProvedOperands for OneWord {
    fn operand(&self, origin: &SourceOriginId, word: Span) -> Option<ProvedValue> {
        (matches!(origin.kind(), SourceOriginKind::Authored(image) if *image == self.image)
            && word == self.word)
            .then(|| ProvedValue {
                value: ExactValue::text(self.text),
            })
    }

    fn fingerprint(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::hash::DefaultHasher::new();
        (&self.image, self.word.start(), self.word.end(), self.text).hash(&mut hasher);
        hasher.finish()
    }
}

fn level_argument(bindings: &SourceCommandBindings, source: &str) -> Option<String> {
    let offset = u32::try_from(source.find("uplevel").unwrap()).unwrap();
    bindings
        .invocation_at_source("uplevel", offset)
        .evaluated_written_argument_value(0)
        .map(str::to_owned)
}

#[test]
fn a_proved_operand_answers_an_open_variable_read() {
    crate::install_surfaces();
    let source = "uplevel $lvl {set made 1}\n";
    let input = input();
    let current = input.context_registry();
    let registry = current.commands().facts();
    let image = SourceImage::document(source);
    let analyse = |proved: Option<Arc<dyn ProvedOperands>>| {
        let options = tcl_binding::command_binding::SourceAnalysisOptions::default();
        match proved {
            Some(proved) => SourceCommandBindings::analyse_with_proved(
                &image,
                &VariableExecutionFrame::Global,
                input.lexer_config(),
                registry,
                options,
                proved,
            ),
            None => SourceCommandBindings::analyse_image_in_frame_with_options(
                &image,
                &VariableExecutionFrame::Global,
                input.lexer_config(),
                registry,
                options,
            ),
        }
        .unwrap()
    };
    let word = Span::new(8, 12);
    assert_eq!(&source[word.as_range()], "$lvl");
    let open = analyse(None);
    assert_eq!(level_argument(&open, source), None);
    let proved = analyse(Some(Arc::new(OneWord {
        image: image.clone(),
        word,
        text: "#0",
    })));
    assert_eq!(level_argument(&proved, source).as_deref(), Some("#0"));
    // Another document's answer never reaches this one.
    let foreign = analyse(Some(Arc::new(OneWord {
        image: SourceImage::document("set lvl #0\n"),
        word,
        text: "#0",
    })));
    assert_eq!(level_argument(&foreign, source), None);
    // The memo keeps interpretations under different supplies apart.
    assert_eq!(level_argument(&analyse(None), source), None);
}

fn options<'a>(
    input: &tcl_model::input::ResolvedAnalysisInput,
    registry: tcl_registry::facts::FactView<'a>,
) -> UnitBuildOptions<'a> {
    UnitBuildOptions {
        registry,
        defer_top_level: false,
        config: input.lexer_config(),
        dialect: Some(input.unit_profile()),
        external_call_sites: None,
        declared_commands: None,
    }
}

/// The proved reads of a finished fixpoint, supplied again.
struct Reads {
    image: SourceImage,
    reads: Vec<(Span, String)>,
}

impl ProvedOperands for Reads {
    fn operand(&self, origin: &SourceOriginId, word: Span) -> Option<ProvedValue> {
        matches!(origin.kind(), SourceOriginKind::Authored(image) if *image == self.image)
            .then_some(())?;
        let (_, text) = self.reads.iter().find(|(span, _)| *span == word)?;
        Some(ProvedValue {
            value: ExactValue::text(text.clone()),
        })
    }

    fn fingerprint(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::hash::DefaultHasher::new();
        self.image.hash(&mut hasher);
        for (span, text) in &self.reads {
            (span.start(), span.end(), text).hash(&mut hasher);
        }
        hasher.finish()
    }
}

/// Spike 94's eight cases and the rounds its probe measured
/// (`docs/work/name-handling/binding-value-fixpoint-spike.md`).
const SPIKE_CASES: [(&str, &str, usize); 8] = [
    (
        "e01-eval-var",
        include_str!(
            "../../../../docs/work/name-handling/handover/oo-dispatch-probe/dynamic/e01-eval-var.tcl"
        ),
        1,
    ),
    (
        "e03-uplevel",
        include_str!(
            "../../../../docs/work/name-handling/handover/oo-dispatch-probe/dynamic/e03-uplevel.tcl"
        ),
        1,
    ),
    (
        "e04-upvar",
        include_str!(
            "../../../../docs/work/name-handling/handover/oo-dispatch-probe/dynamic/e04-upvar.tcl"
        ),
        1,
    ),
    (
        "e18-uplevel-proc-def",
        include_str!(
            "../../../../docs/work/name-handling/handover/oo-dispatch-probe/dynamic/e18-uplevel-proc-def.tcl"
        ),
        1,
    ),
    (
        "e21-upvar-array-elem",
        include_str!(
            "../../../../docs/work/name-handling/handover/oo-dispatch-probe/dynamic/e21-upvar-array-elem.tcl"
        ),
        1,
    ),
    (
        "e01-computed-head",
        "set head [lreverse {set}]\n$head value 1\nputs $value\n",
        1,
    ),
    (
        "e03-computed-level",
        "set lvl [format %s #0]\nuplevel $lvl {set made 1}\nputs $made\n",
        2,
    ),
    (
        "e21-computed-array-name",
        "set a(1) x\nset name [lreverse {a(1)}]\nupvar #0 $name e\nset e y\nputs $a(1)\n",
        1,
    ),
];

#[test]
fn spike_94_cases_converge_in_the_measured_rounds() {
    crate::install_surfaces();
    let input = input();
    let current = input.context_registry();
    for (name, source, rounds) in SPIKE_CASES {
        let fixpoint = CompilationUnit::build_to_binding_fixpoint(
            source,
            options(&input, current.commands().facts()),
            &input,
        );
        assert!(fixpoint.converged(), "{name}");
        assert_eq!(fixpoint.rounds(), rounds, "{name}");
    }
}

#[test]
fn the_computed_level_round_supplies_the_folded_level() {
    crate::install_surfaces();
    let input = input();
    let current = input.context_registry();
    let source = SPIKE_CASES[6].1;
    let fixpoint = CompilationUnit::build_to_binding_fixpoint(
        source,
        options(&input, current.commands().facts()),
        &input,
    );
    let level = source.find("$lvl").unwrap();
    let proved: Vec<_> = fixpoint.proved_reads().collect();
    assert_eq!(proved.len(), 1);
    assert_eq!(proved[0].0.start() as usize, level);
    assert_eq!(&source[proved[0].0.as_range()], "$lvl");
    assert_eq!(proved[0].1, "#0");
    // The supplied level re-binds sites: the realm differs from binding's own.
    let analyse = || {
        tcl_diagnostics::analyser::Analyser::new()
            .with_resolved_input(input.clone())
            .analyse(source, "tcl8.6")
    };
    let supply: Arc<dyn ProvedOperands> = Arc::new(Reads {
        image: SourceImage::document(source),
        reads: vec![(proved[0].0, proved[0].1.to_owned())],
    });
    let supplied = tcl_binding::command_binding::with_proved_operands(supply, analyse);
    let own = analyse();
    assert_ne!(
        supplied.retained_command_realm(),
        own.retained_command_realm()
    );
}

/// Spike 94's fresh-versus-incremental check: under a fixpoint's final
/// supply, the analyser's fresh walk and its walk over an incrementally
/// re-segmented predecessor retain the same command realm.
#[test]
fn spike_94_fresh_and_incremental_walks_agree_under_the_final_supply() {
    crate::install_surfaces();
    let input = input();
    let current = input.context_registry();
    for (name, source, _) in SPIKE_CASES {
        let fixpoint = CompilationUnit::build_to_binding_fixpoint(
            source,
            options(&input, current.commands().facts()),
            &input,
        );
        let supply: Arc<dyn ProvedOperands> = Arc::new(Reads {
            image: SourceImage::document(source),
            reads: fixpoint
                .proved_reads()
                .map(|(span, text)| (span, text.to_owned()))
                .collect(),
        });
        let fresh = tcl_binding::command_binding::with_proved_operands(supply.clone(), || {
            tcl_diagnostics::analyser::Analyser::new()
                .with_resolved_input(input.clone())
                .analyse(source, "tcl8.6")
        });
        // Replace the final command, reusing the segmented prefix.
        let start = source.trim_end().rfind('\n').unwrap();
        let before = format!("{}\nset probe_predecessor 0\n", &source[..start]);
        let commands = tcl_source::segment::segment_commands_with_offset_and_config(
            &before,
            0,
            input.lexer_config(),
        );
        let incremental = tcl_binding::command_binding::with_proved_operands(supply, || {
            let commands = tcl_source::segment::segment_commands_incremental(
                &before,
                &commands,
                source,
                input.lexer_config(),
            );
            tcl_diagnostics::analyser::Analyser::new()
                .with_resolved_input(input.clone())
                .analyse_commands(source, &commands, "tcl8.6", false)
        });
        assert_eq!(
            fresh.retained_command_realm(),
            incremental.retained_command_realm(),
            "{name}: retained realms differ"
        );
        assert!(fresh.retained_command_realm().is_some(), "{name}");
    }
}

#[test]
fn a_body_with_nothing_to_prove_takes_one_round() {
    crate::install_surfaces();
    let input = input();
    let current = input.context_registry();
    let source = "proc p {x} {return [expr {$x + 1}]}\nputs [p 1]\n";
    let fixpoint = CompilationUnit::build_to_binding_fixpoint(
        source,
        options(&input, current.commands().facts()),
        &input,
    );
    assert!(fixpoint.converged());
    assert_eq!(fixpoint.rounds(), 1);
    assert!(BINDING_FIXPOINT_ROUNDS >= fixpoint.rounds());
    assert_eq!(fixpoint.proved_reads().count(), 0);
}
