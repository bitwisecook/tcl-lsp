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

//! The scripts the module runs whose text is a value: `eval $script`, or a
//! `switch` whose arms a variable holds.
//!
//! The walk sees no creation in such a script. Where the lattice proves the
//! value, the script is read as Tcl would select and run it. Where it does
//! not, the script may be any text the document writes, so a creation of the
//! child written anywhere in it, code or data, may be what runs.

use std::cell::OnceCell;

use tcl_lexer::{LexerConfig, Span, TokenType};
use tcl_registry::hooks::AnalyserHookId;
use tcl_registry::{ArgRole, CommandRegistry, Traits, TransitionSubject};
use tcl_syntax::word_rules::WordValueRules;

use super::LoadOrder;
use crate::analyser::Analyser;
use crate::analyser::handlers::{created_interpreter, interp_path_key};
use crate::analyser::state::PendingInterpEval;
use crate::compilation_unit::{CompilationUnit, FunctionUnit};
use crate::depth_guard::MAX_BRACKET_TEXT_DEPTH;
use crate::ir::{Script, Statement, WordExpr};
use crate::value_provenance::{proven_texts_at, pure_copy_source};
use crate::value_transfer::{WordForm, literal_selection_with_list};

pub(super) struct ComputedScripts<'a> {
    analyser: &'a Analyser,
    source: &'a str,
    registry: &'a CommandRegistry,
    config: LexerConfig,
    scripts: Vec<ComputedScript>,
    /// Every child the document's text creates.
    written: OnceCell<Creations>,
}

/// One statement's computed script.
struct ComputedScript {
    /// The statement that runs it.
    span: Span,
    /// The scripts it may run, where its value is proven.
    texts: Option<Vec<String>>,
    /// The key of the child that runs it, where it is not this interpreter.
    child: Option<String>,
}

impl ComputedScript {
    /// Whether the interpreter that runs the script is the one at `key` or
    /// under it, which such a script can never create.
    fn needs(&self, key: &str) -> bool {
        self.child
            .as_deref()
            .and_then(|child| child.strip_prefix(key))
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
    }
}

/// The children some text may create.
#[derive(Default)]
struct Creations {
    /// The last name of each literal path.
    names: Vec<String>,
    /// The text creates a child whose name it does not show.
    unnamed: bool,
    /// The text runs a command only the module or a value can explain.
    unknown: bool,
}

impl Creations {
    fn may_name(&self, key: &str) -> bool {
        let name = last_name(key);
        self.unnamed || self.names.iter().any(|created| created == name)
    }
}

/// A word of a command, as the statement evaluates it.
struct Word {
    text: String,
    form: WordForm,
    /// Its text is not its value.
    computed: bool,
}

impl<'a> ComputedScripts<'a> {
    pub(super) fn of(
        analyser: &'a Analyser,
        cu: &'a CompilationUnit,
        registry: &'a CommandRegistry,
    ) -> Self {
        let mut computed = Self {
            analyser,
            source: &cu.source,
            registry,
            config: crate::dynamic_names::lexer_config_for(registry),
            scripts: Vec::new(),
            written: OnceCell::new(),
        };
        let module = &cu.ir_module;
        computed.collect(&module.top_level, &cu.top_level);
        for (name, procedure) in module.procedures.iter().chain(&module.body_units) {
            let unit = cu.procedures.get(name).or_else(|| cu.body_units.get(name));
            if let Some(unit) = unit {
                computed.collect(&procedure.body, unit);
            }
        }
        for (name, method) in &module.methods {
            if let Some(unit) = cu.methods.get(name) {
                computed.collect(&method.body, unit);
            }
        }
        computed
    }

    /// Whether a computed script that may run before `site` may create its
    /// child.
    pub(super) fn may_create(&self, site: &PendingInterpEval, order: &LoadOrder<'_>) -> bool {
        // A load-time deletion retires what ran before it.
        let retired = self
            .analyser
            .deferred_diagnostics
            .interp_events
            .iter()
            .filter(|event| {
                !event.in_body && event.offset < site.span.start() && event.deletes(&site.key)
            })
            .map(|event| event.offset)
            .max();
        self.scripts.iter().any(|script| {
            let at = script.span.start();
            let runs = site.in_body
                || match self.analyser.result.enclosing_definition_qualified_name(at) {
                    Some(definition) => {
                        order.may_run_before(definition, site.evaluated_arguments_at)
                    }
                    None => {
                        at < site.evaluated_arguments_at
                            && retired.is_none_or(|deleted| deleted < script.span.end())
                    }
                };
            runs && !script.needs(&site.key) && self.script_may_create(script, &site.key)
        })
    }

    fn script_may_create(&self, script: &ComputedScript, key: &str) -> bool {
        let written = || {
            self.written
                .get_or_init(|| {
                    let mut written = Creations::default();
                    self.read(self.source, false, &mut written, 0);
                    written
                })
                .may_name(key)
        };
        let Some(texts) = &script.texts else {
            return written();
        };
        let mut run = Creations::default();
        for text in texts {
            self.read(text, false, &mut run, 0);
        }
        run.may_name(key) || (run.unknown && written())
    }

    /// Record each computed script the statements of `script` run.
    fn collect(&mut self, script: &Script, unit: &FunctionUnit) {
        let mut found = Vec::new();
        crate::ir::for_each_statement(script, &mut |statement| {
            let span = statement.span();
            if let Some(words) = statement_words(statement) {
                found.extend(self.computed_script(&words, span, unit));
            }
            let substitutions =
                crate::ir_helpers::evaluated_command_substitutions(statement, self.registry);
            for command in substitutions.all_commands() {
                let words: Vec<Word> = command
                    .iter()
                    .map(|word| Word {
                        text: if word.substituted {
                            word.raw.clone()
                        } else {
                            word.text.clone()
                        },
                        form: match word.raw.as_bytes().first() {
                            _ if word.substituted || word.expanded => WordForm::Unproven,
                            Some(b'{') => WordForm::Braced,
                            Some(b'"') => WordForm::Quoted,
                            _ => WordForm::Bare,
                        },
                        computed: word.substituted || word.expanded,
                    })
                    .collect();
                found.extend(self.computed_script(&words, span, unit));
            }
        });
        self.scripts.extend(found);
    }

    fn computed_script(
        &self,
        words: &[Word],
        span: Span,
        unit: &FunctionUnit,
    ) -> Option<ComputedScript> {
        let (head, args) = words.split_first()?;
        if head.computed {
            // An unproven head is a command, and only a proven one is known
            // to be a creation.
            return Some(ComputedScript {
                span,
                texts: Some(vec![self.joined(words, span, unit)?]),
                child: None,
            });
        }
        let head = self
            .analyser
            .head_identities
            .head_words(&head.text, span.start())
            .resolved;
        let texts: Vec<&str> = args.iter().map(|word| word.text.as_str()).collect();
        let child = self
            .registry
            .resolve_call(head, &texts, None)
            .filter(|call| call.analyser_hook == Some(AnalyserHookId::InterpEval))
            .and_then(|_| args.get(1))
            .filter(|path| !path.computed)
            .map(|path| interp_path_key(&path.text));
        let list = self.computed_case_list(head, args, &texts);
        let bodies = self
            .registry
            .arg_indices_for_role(head, &texts, ArgRole::Body);
        if list.is_none()
            && self
                .registry
                .invocation_traits(head, &texts, None)
                .contains(Traits::SCRIPT_CONCATENATES_ARGS)
        {
            let script = args.get(bodies.into_iter().min()?..)?;
            return script
                .iter()
                .any(|word| word.computed)
                .then(|| ComputedScript {
                    span,
                    texts: match script {
                        [word] => self.values(word, span, unit),
                        _ => self.joined(script, span, unit).map(|text| vec![text]),
                    },
                    child,
                });
        }
        let index = list.or_else(|| {
            bodies
                .into_iter()
                .find(|&index| args.get(index).is_some_and(|word| word.computed))
        })?;
        let texts = self
            .values(&args[index], span, unit)
            .and_then(|values| match list {
                Some(_) => values
                    .iter()
                    .map(|value| self.selected_arms(head, args, index, value, span, unit))
                    .collect::<Option<Vec<_>>>()
                    .map(|arms| arms.concat()),
                // A further word may be another script.
                None => (index + 1 == args.len()).then_some(values),
            });
        Some(ComputedScript { span, texts, child })
    }

    /// The position of a clause list whose text is a value. The registry
    /// reads a clause list from its text, so an even one stands in for it.
    fn computed_case_list(&self, head: &str, args: &[Word], texts: &[&str]) -> Option<usize> {
        let last = args.len().checked_sub(1).filter(|&at| args[at].computed)?;
        let mut words = texts.to_vec();
        words[last] = "pattern body";
        let (_, call) =
            self.registry
                .case_invocation(head, &words, self.registry.own_surface_query())?;
        call.clause_list_index.filter(|&at| at == last)
    }

    /// The words joined into one script, where each has one proven value.
    fn joined(&self, words: &[Word], span: Span, unit: &FunctionUnit) -> Option<String> {
        let values: Vec<String> = words
            .iter()
            .map(|word| {
                if !word.computed {
                    return Some(word.text.clone());
                }
                <[String; 1]>::try_from(self.values(word, span, unit)?)
                    .ok()
                    .map(|[value]| value)
            })
            .collect::<Option<_>>()?;
        Some(values.join(" "))
    }

    /// Every value a computed word may hold, where it is one variable whose
    /// values are proven.
    fn values(&self, word: &Word, span: Span, unit: &FunctionUnit) -> Option<Vec<String>> {
        let name = pure_copy_source(&word.text, self.config)?;
        proven_texts_at(unit, span.start(), name, self.config)
    }

    /// The arm bodies a case list holding `value` may run.
    fn selected_arms(
        &self,
        head: &str,
        args: &[Word],
        index: usize,
        value: &str,
        span: Span,
        unit: &FunctionUnit,
    ) -> Option<Vec<String>> {
        let elements = WordValueRules::from_config(&self.config)
            .split_list(value)
            .ok()?;
        let elements: Vec<&str> = elements.iter().map(AsRef::as_ref).collect();
        let proven: Vec<(String, WordForm)> = args
            .iter()
            .enumerate()
            .map(|(at, word)| {
                if at == index {
                    return (value.to_owned(), WordForm::Braced);
                }
                let value = word.computed.then(|| self.values(word, span, unit));
                match value.flatten().as_deref() {
                    Some([value]) => (value.clone(), WordForm::Bare),
                    _ => (word.text.clone(), word.form),
                }
            })
            .collect();
        let proven: Vec<(&str, WordForm)> = proven
            .iter()
            .map(|(text, form)| (text.as_str(), *form))
            .collect();
        let selection =
            literal_selection_with_list(self.registry, head, &proven, None, (index, &elements));
        let body = |arm: usize| elements.get(2 * arm + 1).map(|&body| body.to_owned());
        Some(match selection {
            Some(selection) => selection
                .fact
                .bodies
                .iter()
                .flatten()
                .filter_map(|&arm| body(arm))
                .collect(),
            None => (0..elements.len() / 2).filter_map(body).collect(),
        })
    }

    /// Add every child `text` may create, read as a script with each script
    /// or list its words hold. `quoted` is set where `text` is one of those
    /// words, which may be only the start of a command.
    fn read(&self, text: &str, quoted: bool, creations: &mut Creations, depth: u32) {
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            creations.unknown = true;
            return;
        }
        let map = tcl_lexer::SourceMap::new(text);
        let commands =
            crate::segmenter::segment_commands_with_offset_and_config(text, 0, self.config);
        let is_prefix = quoted && commands.len() == 1;
        for command in commands {
            for &token in &command.all_tokens {
                match token.kind {
                    TokenType::Cmd => self.read(map.token_text(token), false, creations, depth + 1),
                    TokenType::Str | TokenType::Esc => {
                        let word = map.token_text(token);
                        if word.contains(|c: char| c.is_ascii_whitespace())
                            && word.len() < text.len()
                        {
                            self.read(word, true, creations, depth + 1);
                        }
                    }
                    _ => {}
                }
            }
            let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
            let Some(call) = self
                .registry
                .resolve_invocation(command.name(), &args, None)
            else {
                creations.unknown = true;
                continue;
            };
            match created_interpreter(&call.state_transitions()) {
                Some((Some(TransitionSubject::Literal(path)), _)) => {
                    creations.names.push(last_name(&path).to_owned());
                }
                Some((Some(TransitionSubject::Unknown { .. }), _)) => creations.unnamed = true,
                // Tcl picks a fresh name, unless the word is a prefix that a
                // script joins to a name.
                Some((None, _)) => creations.unnamed |= is_prefix,
                None => {}
            }
        }
    }
}

/// The words of the command `statement` keeps as written.
fn statement_words(statement: &Statement) -> Option<Vec<Word>> {
    let (Statement::Call {
        tokens: Some(tokens),
        ..
    }
    | Statement::Barrier {
        tokens: Some(tokens),
        ..
    }) = statement
    else {
        return None;
    };
    Some(
        tokens
            .word_exprs
            .iter()
            .map(|word| {
                let (form, computed) = match word {
                    WordExpr::Literal { .. } => (WordForm::Bare, false),
                    WordExpr::BracedLiteral { .. } => (WordForm::Braced, false),
                    _ => (WordForm::Unproven, true),
                };
                Word {
                    text: word.legacy_text(),
                    form,
                    computed,
                }
            })
            .collect(),
    )
}

/// The last name of an interpreter path or key.
pub(super) fn last_name(path: &str) -> &str {
    path.split_whitespace().next_back().unwrap_or_default()
}
