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

use tcl_compiler::command_binding::{ProvedOperands, ProvedValue, SourceCommandBindings};
use tcl_compiler::compilation_unit::{BINDING_FIXPOINT_ROUNDS, CompilationUnit, UnitBuildOptions};
use tcl_lexer::{SourceImage, Span};
use tcl_names::origin::{SourceOriginId, SourceOriginKind};
use tcl_names::variable::VariableExecutionFrame;
use tcl_registry::value_transfer::ExactValue;

fn input() -> tcl_model::input::ResolvedAnalysisInput {
    tcl_compiler::analyser::Analyser::new()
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
        let options = tcl_compiler::command_binding::SourceAnalysisOptions::default();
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

#[test]
fn the_unit_build_feeds_sccp_values_back_to_binding() {
    crate::install_surfaces();
    let input = input();
    let current = input.context_registry();
    // Spike 94's computed-level case: SCCP folds `format %s #0`, and the
    // second round binds `uplevel` with the level it proved.
    let source = "set lvl [format %s #0]\nuplevel $lvl {set made 1}\nputs $made\n";
    let fixpoint = CompilationUnit::build_to_binding_fixpoint(
        source,
        options(&input, current.commands().facts()),
        &input,
    );
    assert!(fixpoint.converged());
    assert_eq!(fixpoint.rounds(), 2);
    let level = source.find("$lvl").unwrap();
    assert!(fixpoint.proved_reads().any(|(span, text)| {
        span.start() as usize == level && &source[span.as_range()] == "$lvl" && text == "#0"
    }));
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
