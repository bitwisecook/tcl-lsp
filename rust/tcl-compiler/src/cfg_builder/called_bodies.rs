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

//! The scripts a body's commands run in the body's own frame before they
//! return, beyond those the IR nests: a body word of a command kept whole
//! (`dict with d {…}`, `[if 1 {…}]`) and the command a command prefix names
//! (`lsort -command cmp`).
//!
//! The per-procedure summaries read a body without regard to order, so
//! appending these scripts to it is all they need to see them.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

use tcl_registry::frame_effect::{FrameArgLayout, FrameLevel};
use tcl_registry::hover::{OptionSpec, ScriptTiming};
use tcl_registry::{
    ArgRole, CommandRegistry, InvocationArguments, InvocationWord, InvocationWords, ReturnElements,
    Traits,
};
use tcl_syntax::list::list_element;
use tcl_syntax::word_rules::WordValueRules;

use super::global_write_info::{BodySubstitutions, lambda_parameters, statement_command_namespace};
use super::handed_scripts::{Lambda, ScriptTaker, ScriptTakers};
use super::upvar_info::{collect_upvar_targets_with_registry, lower_frame_body};
use crate::command_binding::{ModuleCommandBindings, ResolvedCommandTarget};
use crate::ir::{Procedure, Script, Statement};
use crate::ir_helpers::{ExecutionNamespace, nested_execution_bodies};
use crate::read_scripts::ReadScripts;
use crate::registry_invocation::{EffectiveInvocationWord, effective_command_arguments};
use crate::segmenter::segment_commands_local;
use crate::signature_scan::arity::is_variadic_formal_name;

/// Stands for a script that is computed: a call of a computed command.
const COMPUTED_SCRIPT: &str = "{*}$_";

/// Stands for a clause list that is built.
const PLACEHOLDER_CLAUSES: &str = "{} {}";

/// What a command whose body runs in another frame, or later, declares.
const OTHER_FRAME_BODY: Traits = Traits::DEFINES_PROCEDURE
    .union(Traits::BODY_RUNS_IN_OWN_FRAME)
    .union(Traits::EVALUATES_IN_SHIFTED_FRAME);

/// More distinct scripts than this in one frame count as computed.
const MAX_CALLED_SCRIPTS: usize = 256;

/// The scripts one compilation has lowered with one registry, by source.
///
/// Every function that encloses a body kept whole reads that body, so nested
/// `namespace eval`s would otherwise lower the inner ones once per level.
#[derive(Clone, Default)]
pub(super) struct LoweredScripts(Rc<RefCell<HashMap<String, Rc<Script>>>>);

impl LoweredScripts {
    pub(super) fn get(&self, source: &str, registry: &CommandRegistry) -> Rc<Script> {
        if let Some(script) = self.0.borrow().get(source) {
            return Rc::clone(script);
        }
        let script = Rc::new(lower_frame_body(source, registry).top_level);
        self.0
            .borrow_mut()
            .insert(source.to_owned(), Rc::clone(&script));
        script
    }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.0.borrow().len()
    }
}

/// A procedure with the body the summaries read.
pub(super) struct ProcedureBody<'m> {
    pub(super) name: &'m String,
    pub(super) procedure: &'m Procedure,
    /// [`with_called_bodies`] of the procedure's body.
    pub(super) body: Cow<'m, Script>,
    /// The parameters whose value the procedure runs as a script in its own
    /// frame: `s` in `proc run {s} {eval $s}`.
    pub(super) script_params: BTreeSet<String>,
    /// The other scripts its commands run ([`FrameScripts`]).
    pub(super) scripts: FrameScripts,
}

/// What the commands of one frame run in frames other than it.
#[derive(Clone, Default)]
pub(super) struct FrameScripts {
    /// The lambdas they apply.
    pub(super) lambdas: BTreeSet<Lambda>,
    /// Those a script in another frame applies (`uplevel 1 {apply …}`).
    pub(super) selected_lambdas: BTreeSet<Lambda>,
    /// Each variable a script run further out is built from, with the frame
    /// the script runs in: `s` at level 1 in `uplevel 1 $s`.
    pub(super) outer_variables: BTreeSet<(FrameLevel, String)>,
    /// It applies a lambda whose text nothing here shows (`apply $::f $n`).
    unread_lambda: bool,
    /// The variables whose `set`s give every lambda it applies from them.
    lambda_variables: BTreeSet<String>,
}

impl FrameScripts {
    /// Whether a frame with the parameters `params` applies a lambda that may
    /// be another than [`Self::lambdas`] holds.
    pub(super) fn applies_an_unread_lambda(&self, params: &[String]) -> bool {
        self.unread_lambda
            || params
                .iter()
                .any(|name| self.lambda_variables.contains(name))
    }
}

/// Every procedure of `module` in qualified-name order. A short name two
/// procedures share is a lookup key both write, so the winner must not depend
/// on `HashMap` order.
pub(super) fn procedure_bodies<'m>(
    module: &'m crate::ir::Module,
    registry: &CommandRegistry,
    aliases: &ModuleCommandBindings,
    read: &ReadScripts,
) -> Vec<ProcedureBody<'m>> {
    let lowered = LoweredScripts::default();
    let mut entries: Vec<_> = module.procedures.iter().collect();
    entries.sort_by(|a, b| a.0.cmp(b.0));
    entries
        .into_iter()
        .map(|(name, procedure)| {
            let (called, mut script_params, scripts) =
                Frame::new(registry, aliases, &lowered, &procedure.body)
                    .reading(read)
                    .called(&ExecutionNamespace::exact(&procedure.execution_namespace));
            script_params.retain(|name| procedure.params.contains(name));
            ProcedureBody {
                name,
                procedure,
                body: followed_by(&procedure.body, called),
                script_params,
                scripts,
            }
        })
        .collect()
}

/// `body` followed by each script its commands run in its own frame before
/// they return.
pub(super) fn with_called_bodies<'a>(
    body: &'a Script,
    registry: &CommandRegistry,
    aliases: &ModuleCommandBindings,
    namespace: &str,
    lowered: &LoweredScripts,
) -> Cow<'a, Script> {
    let (called, ..) =
        Frame::new(registry, aliases, lowered, body).called(&ExecutionNamespace::exact(namespace));
    followed_by(body, called)
}

/// [`with_called_bodies`] with the scripts the body hands to `takers` too, the
/// variables whose value it runs as a script, and its other scripts.
pub(super) fn with_handed_scripts<'a>(
    body: &'a Script,
    registry: &CommandRegistry,
    aliases: &ModuleCommandBindings,
    namespace: &str,
    takers: &ScriptTakers,
    lowered: &LoweredScripts,
) -> (Cow<'a, Script>, BTreeSet<String>, FrameScripts) {
    let mut frame = Frame::new(registry, aliases, lowered, body);
    frame.takers = Some(takers);
    let (called, script_variables, scripts) = frame.called(&ExecutionNamespace::exact(namespace));
    (followed_by(body, called), script_variables, scripts)
}

fn followed_by(body: &Script, called: Vec<Statement>) -> Cow<'_, Script> {
    if called.is_empty() {
        return Cow::Borrowed(body);
    }
    let mut body = body.clone();
    body.statements.extend(called);
    Cow::Owned(body)
}

/// The scripts one frame's commands run in it.
struct Frame<'r> {
    registry: &'r CommandRegistry,
    aliases: &'r ModuleCommandBindings,
    lowered: &'r LoweredScripts,
    substitutions: BodySubstitutions<'r>,
    read: Option<ReadScripts>,
    /// Scripts still to be lowered.
    pending: Vec<String>,
    /// The same scripts as statements, and what enclosed `uplevel` bodies run
    /// in frames of their own.
    called: Vec<Statement>,
    body: &'r Script,
    /// [`held_values`] of `body`, read when a script is first kept in one.
    held: Option<BTreeMap<String, Vec<HeldValue>>>,
    /// [`names_beside_sets`] of `body`, read when a lambda is first kept in a
    /// variable.
    beside_sets: Option<BTreeSet<String>>,
    /// The variables whose value the frame runs as a script.
    script_variables: BTreeSet<String>,
    scripts: FrameScripts,
    /// The procedures and lambdas that run a script they are handed.
    takers: Option<&'r ScriptTakers>,
}

/// A word of a call, as the procedure it calls is handed it.
struct HandedWord {
    /// The value, or how the word is spelled where it is computed.
    text: String,
    literal: bool,
    /// It stands for any number of words.
    expanded: bool,
}

impl HandedWord {
    fn literal(value: &str) -> Self {
        Self {
            text: value.to_owned(),
            literal: true,
            expanded: false,
        }
    }
}

/// A value a `set` gives a variable.
#[derive(Clone)]
enum HeldValue {
    /// It substitutes nothing.
    Literal(String),
    /// The text of the word that builds it.
    Built(String),
}

/// The values the plain `set`s of `script` give each scalar.
fn held_values(script: &Script) -> BTreeMap<String, Vec<HeldValue>> {
    let mut held: BTreeMap<String, Vec<HeldValue>> = BTreeMap::new();
    crate::ir::for_each_statement(script, &mut |stmt| match stmt {
        Statement::AssignConst { name, value, .. } => held
            .entry(name.clone())
            .or_default()
            .push(HeldValue::Literal(value.clone())),
        Statement::AssignValue { name, value, .. } => {
            let value = if value.contains(['$', '[', '\\']) {
                HeldValue::Built(value.clone())
            } else {
                HeldValue::Literal(value.clone())
            };
            held.entry(name.clone()).or_default().push(value);
        }
        _ => {}
    });
    held
}

/// The words of `script` that may name a variable something other than a plain
/// `set` writes or links: `f` in `global f`, `append f $x`, `[set f $x]`.
fn names_beside_sets(script: &Script, registry: &CommandRegistry) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    crate::ir::for_each_statement(script, &mut |stmt| {
        for words in
            crate::ir_helpers::evaluated_command_substitutions(stmt, registry).all_commands()
        {
            names.extend(words.iter().skip(1).map(|word| word.text.clone()));
        }
        if matches!(
            stmt,
            Statement::AssignConst { .. } | Statement::AssignValue { .. }
        ) {
            return;
        }
        names.extend(crate::ssa::defs_of_with_registry(stmt, Some(registry)));
        names.extend(written_texts(stmt).into_iter().map(str::to_owned));
        if let Statement::Foreach { iterators, .. } = stmt {
            names.extend(iterators.iter().flat_map(|group| group.vars.clone()));
        }
    });
    names
}

/// `name` when `word` is `$name` or `${name}`.
pub(super) fn scalar_read(word: &str) -> Option<&str> {
    let name = word.strip_prefix('$')?;
    Some(
        name.strip_prefix('{')
            .and_then(|name| name.strip_suffix('}'))
            .unwrap_or(name),
    )
}

fn followed_by_operands(script: &str, operands: &str) -> String {
    match operands {
        "" => script.to_owned(),
        operands => format!("{script} {operands}"),
    }
}

impl<'r> Frame<'r> {
    fn new(
        registry: &'r CommandRegistry,
        aliases: &'r ModuleCommandBindings,
        lowered: &'r LoweredScripts,
        body: &'r Script,
    ) -> Self {
        Self {
            registry,
            aliases,
            lowered,
            substitutions: BodySubstitutions::new(registry),
            read: None,
            pending: Vec::new(),
            called: Vec::new(),
            body,
            held: None,
            beside_sets: None,
            script_variables: BTreeSet::new(),
            scripts: FrameScripts::default(),
            takers: None,
        }
    }

    fn reading(mut self, read: &ReadScripts) -> Self {
        self.substitutions = self.substitutions.reading(read);
        self.read = Some(read.clone());
        self
    }

    /// The scripts, the variables that hold one, and what runs elsewhere.
    fn called(
        mut self,
        namespace: &ExecutionNamespace,
    ) -> (Vec<Statement>, BTreeSet<String>, FrameScripts) {
        self.collect(self.body, namespace);
        let mut seen = BTreeSet::new();
        while let Some(source) = self.pending.pop() {
            if seen.contains(&source) {
                continue;
            }
            if seen.len() == MAX_CALLED_SCRIPTS {
                self.called.extend(
                    lower_frame_body(COMPUTED_SCRIPT, self.registry)
                        .top_level
                        .statements,
                );
                break;
            }
            // The cache is keyed by statement address, so it must not outlive
            // the script it describes.
            self.substitutions = BodySubstitutions::new(self.registry);
            if let Some(read) = &self.read {
                self.substitutions = BodySubstitutions::new(self.registry).reading(read);
            }
            let script = self.lowered.get(&source, self.registry);
            self.collect(&script, namespace);
            self.called.extend(script.statements.iter().cloned());
            seen.insert(source);
        }
        (self.called, self.script_variables, self.scripts)
    }

    fn collect(&mut self, script: &Script, namespace: &ExecutionNamespace) {
        for stmt in &script.statements {
            if let Some(command_namespace) = statement_command_namespace(stmt, namespace) {
                let aliases = self.aliases;
                let values = written_values(stmt, self.registry);
                aliases.for_each_resolved_invocation(stmt, command_namespace, |target, words| {
                    let arguments = words.arguments();
                    let prepended = arguments.len().saturating_sub(values.len());
                    let arguments: Vec<_> = (0..arguments.len())
                        .filter_map(|index| {
                            let written = index
                                .checked_sub(prepended)
                                .and_then(|index| values.get(index)?.as_deref());
                            written.map_or_else(
                                || arguments.get(index),
                                |value| Some(InvocationWord::Literal(value)),
                            )
                        })
                        .collect();
                    let words = InvocationWords::structured(words.head(), &arguments);
                    self.invocation(target, words, command_namespace);
                    let texts = written_texts(stmt);
                    self.constructed(target, words, &texts, command_namespace);
                    self.handed(target, words, &texts, command_namespace);
                });
                let embedded: Vec<_> = self
                    .substitutions
                    .get(stmt)
                    .all_commands()
                    .cloned()
                    .collect();
                if let Statement::Call { tokens, .. } | Statement::Barrier { tokens, .. } = stmt
                    && let Some(tokens) = tokens
                {
                    self.held_command(&tokens.argv_texts, command_namespace);
                }
                for words in &embedded {
                    let written: Vec<&str> = words.iter().map(|it| it.text.as_str()).collect();
                    self.held_command(&written, command_namespace);
                    let texts: Vec<&str> = words[1..].iter().map(|it| it.text.as_str()).collect();
                    aliases.for_each_resolved_command_words(
                        words,
                        command_namespace,
                        |target, words| {
                            self.invocation(target, words, command_namespace);
                            self.constructed(target, words, &texts, command_namespace);
                            self.handed(target, words, &texts, command_namespace);
                        },
                    );
                }
            }
            for (body, body_namespace) in nested_execution_bodies(stmt, namespace) {
                if let Statement::UpFrame {
                    span,
                    frame_shift,
                    absolute,
                    ..
                } = stmt
                {
                    let mut frame = Frame::new(self.registry, self.aliases, self.lowered, body);
                    frame.takers = self.takers;
                    let (called, _, scripts) = frame.called(&body_namespace);
                    self.scripts.selected_lambdas.extend(scripts.lambdas);
                    self.scripts
                        .selected_lambdas
                        .extend(scripts.selected_lambdas);
                    self.scripts.unread_lambda |= scripts.unread_lambda;
                    if !called.is_empty() {
                        self.called.push(Statement::UpFrame {
                            span: *span,
                            frame_shift: *frame_shift,
                            absolute: *absolute,
                            body: Script::from_statements(called),
                            tokens: None,
                        });
                    }
                } else {
                    self.collect(body, &body_namespace);
                }
            }
        }
    }

    fn invocation(
        &mut self,
        target: &ResolvedCommandTarget,
        words: InvocationWords<'_>,
        namespace: &str,
    ) {
        if !target.registry_backed {
            return;
        }
        let head = target.command.as_str();
        let arguments = words.arguments();
        self.bodies(head, arguments);
        let (prefixes, computed) = called_prefixes(self.registry, head, arguments);
        if computed {
            self.pending.push(COMPUTED_SCRIPT.to_owned());
        }
        for prefix in prefixes {
            if prefix.at_global_frame {
                self.at_global_frame(&prefix, namespace);
            }
            self.pending.push(prefix.script());
        }
    }

    /// The scripts `target` builds from words that substitute, and runs in
    /// this frame: `eval [list upvar 1 $nm v]`, `catch "upvar 1 $nm v"`. The
    /// text is read as if it stood here, so `$nm` is still a parameter there.
    /// It is one reading: the caller also counts such a script as computed.
    /// A script that substitutes nothing is left to [`Self::invocation`].
    fn constructed(
        &mut self,
        target: &ResolvedCommandTarget,
        values: InvocationWords<'_>,
        texts: &[&str],
        namespace: &str,
    ) {
        if !target.registry_backed {
            return;
        }
        let registry = self.registry;
        let values = values.arguments();
        let words: Vec<&str> = target
            .prepended
            .iter()
            .map(String::as_str)
            .chain(texts.iter().copied())
            .collect();
        let effect = registry.frame_effect(&target.command);
        if let Some(start) =
            effect.and_then(|effect| effect.current_frame_script_start(&words, registry))
        {
            if (start..words.len()).any(|index| values.literal_at(index).is_none()) {
                self.constructed_script(&words[start..].join(" "), namespace);
            }
            return;
        }
        let surface = registry.own_surface_query();
        let traits = registry.invocation_traits(&target.command, &words, surface);
        if effect.is_some() || traits.intersects(OTHER_FRAME_BODY) {
            return;
        }
        let built = |index: &usize| values.literal_at(*index).is_none();
        let template = traits
            .contains(Traits::PERFORMS_SUBSTITUTION)
            .then(|| words.len().checked_sub(1))
            .flatten();
        let expressions = registry.arg_indices_for_role(&target.command, &words, ArgRole::Expr);
        for index in expressions.into_iter().chain(template).filter(built) {
            if let Some(text) = words.get(index) {
                self.constructed_template(text);
            }
        }
        // The registry reads a clause list by its elements, which the text of
        // one that is built does not have.
        let mut placed = words.clone();
        let clause_list = placed.len().checked_sub(1).filter(built).filter(|last| {
            placed[*last] = PLACEHOLDER_CLAUSES;
            registry
                .case_invocation(&target.command, &placed, surface)
                .is_some_and(|(_, invocation)| invocation.clause_list_index == Some(*last))
        });
        if clause_list.is_none() {
            placed.clone_from(&words);
        }
        for index in registry
            .arg_indices_for_role(&target.command, &placed, ArgRole::Body)
            .into_iter()
            .filter(built)
        {
            if registry.script_timing(&target.command, &placed, index, surface)
                != Some(ScriptTiming::SameInvocation)
            {
                continue;
            }
            let Some(text) = words.get(index) else {
                continue;
            };
            if clause_list == Some(index) {
                self.constructed_clauses(text, namespace);
            } else {
                self.constructed_script(text, namespace);
            }
        }
    }

    /// What `target` runs in another frame than this one: a lambda, a script
    /// it is told to run further out, or one it is handed as a procedure.
    fn handed(
        &mut self,
        target: &ResolvedCommandTarget,
        values: InvocationWords<'_>,
        texts: &[&str],
        namespace: &str,
    ) {
        let values = values.arguments();
        let words: Vec<&str> = target
            .prepended
            .iter()
            .map(String::as_str)
            .chain(texts.iter().copied())
            .collect();
        if !target.registry_backed {
            self.hand(&target.command, values, &words, namespace);
            return;
        }
        let registry = self.registry;
        if let Some(effect) = registry
            .frame_effect(&target.command)
            .filter(|effect| effect.layout == FrameArgLayout::ScriptInSelectedFrame)
        {
            let (level, script) = effect.resolve_in(&words, registry);
            let start = words.len() - script.len();
            if (start..words.len()).any(|index| values.literal_at(index).is_none()) {
                self.run_at(level, &script.join(" "), namespace);
            }
            return;
        }
        for index in registry.arg_indices_for_role(
            &target.command,
            &spellings(values),
            ArgRole::LambdaLiteral,
        ) {
            let held = match (values.literal_at(index), words.get(index)) {
                (Some(lambda), _) => vec![lambda.to_owned()],
                (None, Some(word)) => self.applied_lambdas(word, namespace),
                _ => Vec::new(),
            };
            for source in held {
                let Some(lambda) = self.lambda(&source) else {
                    continue;
                };
                let key = lambda.key();
                self.scripts.lambdas.insert(lambda);
                let operands: Vec<_> = (index + 1..values.len())
                    .filter_map(|at| values.get(at))
                    .collect();
                self.hand(
                    &key,
                    InvocationWords::structured(InvocationWord::Literal(&key), &operands)
                        .arguments(),
                    words.get(index + 1..).unwrap_or_default(),
                    namespace,
                );
            }
        }
    }

    /// The lambdas a word that substitutes may be: the values of a variable, or
    /// a built list. Any it may be beside them is noted as unread.
    fn applied_lambdas(&mut self, word: &str, namespace: &str) -> Vec<String> {
        if let Some(lambda) = self.listed_lambda(word, namespace) {
            return vec![lambda];
        }
        let held = scalar_read(word).and_then(|name| self.take_held(name));
        let Some((name, values)) = held else {
            self.scripts.unread_lambda = true;
            return Vec::new();
        };
        let lambdas: Vec<_> = values
            .iter()
            .filter_map(|value| match value {
                HeldValue::Literal(text) => Some(text.clone()),
                HeldValue::Built(text) => self.listed_lambda(text, namespace),
            })
            .collect();
        let (body, registry) = (self.body, self.registry);
        self.scripts.unread_lambda |= lambdas.len() < values.len()
            || self
                .beside_sets
                .get_or_insert_with(|| names_beside_sets(body, registry))
                .contains(&name);
        self.scripts.lambda_variables.insert(name.clone());
        self.put_back(name, values);
        lambdas
    }

    /// The lambda `[list PARAMS BODY …]` builds from words that substitute
    /// nothing.
    fn listed_lambda(&self, word: &str, namespace: &str) -> Option<String> {
        let config = crate::dynamic_names::lexer_config_for(self.registry);
        let listed = self.listed_command(word, config, namespace)?;
        let commands = segment_commands_local(&listed, config);
        let [command] = commands.as_slice() else {
            return None;
        };
        let words = command.argv.iter().zip(&command.texts);
        let elements: Option<Vec<_>> = words
            .zip(&command.single_token_word)
            .map(|((token, text), single)| {
                let braced = *single && token.kind == tcl_lexer::TokenType::Str;
                (braced || !text.contains(['$', '[', '\\', '{'])).then(|| list_element(text))
            })
            .collect();
        elements.map(|elements| elements.join(" "))
    }

    /// The lambda `source` spells. Any other list raises before a body runs.
    fn lambda(&self, source: &str) -> Option<Lambda> {
        let rules = WordValueRules::of_profile(self.registry.profile());
        let elements = rules.split_list(source).ok()?;
        (2..=3).contains(&elements.len()).then(|| Lambda {
            params: lambda_parameters(&elements[0]),
            body: elements[1].to_string(),
            namespace: elements.get(2).map_or_else(
                || "::".to_owned(),
                |name| tcl_syntax::naming::qualify("::", name),
            ),
        })
    }

    /// The literal values the variable `word` reads is given.
    fn held_literals(&mut self, word: &str) -> Vec<String> {
        let Some((name, values)) = scalar_read(word).and_then(|name| self.take_held(name)) else {
            return Vec::new();
        };
        let literals = values
            .iter()
            .filter_map(|value| match value {
                HeldValue::Literal(text) => Some(text.clone()),
                HeldValue::Built(_) => None,
            })
            .collect();
        self.put_back(name, values);
        literals
    }

    /// The scripts among `words` that the procedure or lambda `command` runs.
    fn hand(
        &mut self,
        command: &str,
        values: InvocationArguments<'_>,
        words: &[&str],
        namespace: &str,
    ) {
        let Some(taker) = self.takers.and_then(|takers| takers.get(command)) else {
            return;
        };
        let handed = self.handed_words(values, words, namespace);
        let expanded = handed
            .iter()
            .position(|word| word.expanded)
            .unwrap_or(handed.len());
        for (level, param) in &taker.scripts {
            let Some(index) = taker.params.iter().position(|name| name == param) else {
                continue;
            };
            let takes_rest = is_variadic_formal_name(param) && index + 1 == taker.params.len();
            let given = if expanded <= index {
                &handed[expanded..]
            } else if takes_rest {
                &handed[index..]
            } else {
                &handed[index..(index + 1).min(handed.len())]
            };
            if let ([word], false) = (given, takes_rest) {
                self.take_script(taker, *level, &word.text, word.literal, namespace);
                continue;
            }
            let whole: Vec<_> = given
                .iter()
                .map(|word| {
                    if word.literal {
                        list_element(&word.text)
                    } else {
                        word.text.clone()
                    }
                })
                .collect();
            self.take_script(taker, *level, &whole.join(" "), false, namespace);
            // `foreach s $args {uplevel 1 $s}` runs each one.
            for word in given {
                self.take_script(taker, *level, &word.text, word.literal, namespace);
            }
        }
    }

    /// `words` with the elements of each `{*}[list …]` in its place.
    fn handed_words(
        &self,
        values: InvocationArguments<'_>,
        words: &[&str],
        namespace: &str,
    ) -> Vec<HandedWord> {
        let config = crate::dynamic_names::lexer_config_for(self.registry);
        let mut handed = Vec::new();
        for (at, text) in words.iter().enumerate() {
            if let Some(value) = values.literal_at(at) {
                handed.push(HandedWord::literal(value));
                continue;
            }
            let expanded = matches!(values.get(at), Some(InvocationWord::Expanded));
            let text = text.strip_prefix("{*}").unwrap_or(text);
            let elements = expanded
                .then(|| self.listed_command(text, config, namespace))
                .flatten()
                .map(|list| segment_commands_local(&list, config));
            match elements.as_deref() {
                Some([list]) if !list.texts.iter().any(|word| word.starts_with("{*}")) => {
                    handed.extend(list.texts.iter().map(|word| HandedWord {
                        text: word.clone(),
                        literal: !word.contains(['$', '[', '\\']),
                        expanded: false,
                    }));
                }
                _ => handed.push(HandedWord {
                    text: text.to_owned(),
                    literal: false,
                    expanded,
                }),
            }
        }
        handed
    }

    /// `script`, which `taker` runs at `level`.
    fn take_script(
        &mut self,
        taker: &ScriptTaker,
        level: FrameLevel,
        script: &str,
        literal: bool,
        namespace: &str,
    ) {
        if script.is_empty() {
            return;
        }
        match level {
            FrameLevel::Relative(0) => {
                self.scripts.lambdas.insert(Lambda {
                    params: taker.params.clone(),
                    body: script.to_owned(),
                    namespace: taker.namespace.clone(),
                });
            }
            FrameLevel::Relative(1) if !literal && script.contains(['$', '[']) => {
                self.constructed_script(script, namespace);
            }
            FrameLevel::Relative(1) => self.pending.push(script.to_owned()),
            FrameLevel::Relative(distance) => {
                self.run_at(FrameLevel::Relative(distance - 1), script, namespace);
            }
            level => self.run_at(level, script, namespace),
        }
    }

    /// A script run further out, at `level`: the variables it is built from,
    /// and what it does to the frames beyond that one, as far as it is spelled.
    fn run_at(&mut self, level: FrameLevel, text: &str, namespace: &str) {
        let (shift, absolute) = match level {
            FrameLevel::Relative(0) | FrameLevel::Absolute(0) | FrameLevel::Dynamic => return,
            FrameLevel::Relative(shift) => (shift, false),
            FrameLevel::Absolute(shift) => (shift, true),
        };
        let config = crate::dynamic_names::lexer_config_for(self.registry);
        self.scripts.outer_variables.extend(
            crate::var_refs::vars_in_word(text, self.registry)
                .into_iter()
                .map(|name| (level, name)),
        );
        let mut sources = self.held_literals(text);
        sources.push(
            self.listed_command(text, config, namespace)
                .unwrap_or_else(|| {
                    tcl_lexer::backslash_subst_in(text, config.escapes).into_owned()
                }),
        );
        for source in sources {
            let body = lower_frame_body(&source, self.registry).top_level;
            let seen = collect_upvar_targets_with_registry(&body, &[], self.registry);
            let Ok(frame_shift) = i32::try_from(shift) else {
                continue;
            };
            if seen.reaches_caller() {
                self.called.push(Statement::UpFrame {
                    span: tcl_lexer::Span::new(0, 0),
                    frame_shift,
                    absolute,
                    body,
                    tokens: None,
                });
            }
        }
    }

    /// The scripts in the brackets of a string that is substituted again:
    /// `subst "\[upvar 1 $nm v\]"`, `expr "\[upvar 1 $nm v\] eq {}"`.
    fn constructed_template(&mut self, text: &str) {
        let config = crate::dynamic_names::lexer_config_for(self.registry);
        let text = tcl_lexer::backslash_subst_in(text, config.escapes);
        let mut at = 0;
        while let Some(open) = text[at..].find('[').map(|found| at + found) {
            at = open + 1;
            if let Some(end) = tcl_lexer::command_substitution_end(&text, open) {
                self.pending.push(text[open + 1..end - 1].to_owned());
                at = end;
            }
        }
    }

    /// The scripts in a clause list that is built: each element that
    /// substitutes is read as one, since a pattern that does changes nothing.
    fn constructed_clauses(&mut self, text: &str, namespace: &str) {
        let config = crate::dynamic_names::lexer_config_for(self.registry);
        if let Some(listed) = self.listed_command(text, config, namespace) {
            for command in segment_commands_local(&listed, config) {
                for word in &command.texts {
                    self.constructed_script(word, namespace);
                }
            }
            return;
        }
        let text = tcl_lexer::backslash_subst_in(text, config.escapes);
        let rules = WordValueRules::of_profile(self.registry.profile());
        for element in rules.split_list(&text).unwrap_or_default() {
            if element.contains(['$', '[']) {
                self.pending.push(element.to_string());
            }
        }
    }

    fn constructed_script(&mut self, text: &str, namespace: &str) {
        if !text.contains(['$', '[']) {
            return;
        }
        // A script kept in a variable first: `set s [list upvar 1 $nm v]; eval $s`.
        let (word, operands) = text.split_once(' ').unwrap_or((text, ""));
        if let Some(name) = scalar_read(word) {
            self.script_variables.insert(name.to_owned());
            if let Some((name, values)) = self.take_held(name) {
                for value in &values {
                    let (HeldValue::Literal(script) | HeldValue::Built(script)) = value;
                    let script = followed_by_operands(script, operands);
                    match value {
                        HeldValue::Literal(_) => self.pending.push(script),
                        HeldValue::Built(_) => self.constructed_script(&script, namespace),
                    }
                }
                self.put_back(name, values);
                return;
            }
        }
        let config = crate::dynamic_names::lexer_config_for(self.registry);
        let script = self
            .listed_command(text, config, namespace)
            .unwrap_or_else(|| tcl_lexer::backslash_subst_in(text, config.escapes).into_owned());
        self.pending.push(script);
    }

    /// The command `words` run when a variable holds its first words:
    /// `set s [list upvar 1 $nm v]; {*}$s`, `set c upvar; $c 1 $nm v`. A value
    /// that is neither literal nor a built list is an object or a computed
    /// name, and stays the computed call it is.
    fn held_command(&mut self, words: &[impl AsRef<str>], namespace: &str) {
        let Some((head, operands)) = words.split_first() else {
            return;
        };
        let head = head.as_ref();
        let head = head.strip_prefix("{*}").unwrap_or(head);
        if !head.starts_with(['$', '[']) {
            return;
        }
        let operands: Vec<&str> = operands.iter().map(AsRef::as_ref).collect();
        let operands = operands.join(" ");
        let config = crate::dynamic_names::lexer_config_for(self.registry);
        if let Some(command) = self.listed_command(head, config, namespace) {
            self.pending.push(followed_by_operands(&command, &operands));
            return;
        }
        let Some((name, values)) = scalar_read(head).and_then(|name| self.take_held(name)) else {
            return;
        };
        for value in &values {
            let command = match value {
                HeldValue::Literal(command) => Some(command.clone()),
                HeldValue::Built(word) => self.listed_command(word, config, namespace),
            };
            self.pending
                .extend(command.map(|command| followed_by_operands(&command, &operands)));
        }
        self.put_back(name, values);
    }

    /// What `name` holds. It is taken out so that a value which reads the
    /// variable itself (`set s "$s x"`) ends.
    fn take_held(&mut self, name: &str) -> Option<(String, Vec<HeldValue>)> {
        let body = self.body;
        self.held
            .get_or_insert_with(|| held_values(body))
            .remove_entry(name)
    }

    fn put_back(&mut self, name: String, values: Vec<HeldValue>) {
        self.held.get_or_insert_default().insert(name, values);
    }

    /// The command a `[list COMMAND ARG …]` word builds, as it is written.
    fn listed_command(
        &self,
        word: &str,
        config: tcl_lexer::LexerConfig,
        namespace: &str,
    ) -> Option<String> {
        let inner = word.strip_prefix('[')?.strip_suffix(']')?;
        let commands = segment_commands_local(inner, config);
        let [command] = commands.as_slice() else {
            return None;
        };
        // `[set s [list upvar 1 $nm v]]` is the value it stores.
        if let [Statement::AssignValue { value, .. }] = lower_frame_body(inner, self.registry)
            .top_level
            .statements
            .as_slice()
        {
            return self.listed_command(value, config, namespace);
        }
        let operands: Vec<&str> = command.texts.iter().skip(1).map(String::as_str).collect();
        let targets = self.aliases.targets(command.texts.first()?, namespace);
        let builds_a_list = |target: &ResolvedCommandTarget| {
            target.registry_backed
                && target.prepended.is_empty()
                && self
                    .registry
                    .resolve_invocation(
                        &target.command,
                        &operands,
                        self.registry.own_surface_query(),
                    )
                    .is_some_and(|invocation| {
                        invocation.semantics.return_elements
                            == Some(ReturnElements::ListOfArgs { from: 0 })
                    })
        };
        let start = command.argv.get(1)?.span.start() as usize;
        (!targets.is_empty() && targets.iter().all(builds_a_list))
            .then(|| inner.get(start..).map(str::to_owned))
            .flatten()
    }

    fn bodies(&mut self, head: &str, arguments: InvocationArguments<'_>) {
        let registry = self.registry;
        let spellings = spellings(arguments);
        let surface = registry.own_surface_query();
        if registry
            .invocation_traits(head, &spellings, surface)
            .intersects(OTHER_FRAME_BODY)
        {
            return;
        }
        // `if {*}[list 1 $c]` places no word, and any of them may be a body.
        let first = spellings.first().copied().filter(|word| !word.is_empty());
        if !arguments.has_exact_argv_len() && registry.may_evaluate_in_caller_frame(head, first) {
            self.pending.push(COMPUTED_SCRIPT.to_owned());
        }
        let case = registry
            .case_invocation(head, &spellings, surface)
            .and_then(|(spec, invocation)| Some((spec, invocation.clause_list_index?)));
        for index in registry.arg_indices_for_role(head, &spellings, ArgRole::Body) {
            if registry.script_timing(head, &spellings, index, surface)
                != Some(ScriptTiming::SameInvocation)
            {
                continue;
            }
            let Some(source) = arguments.literal_at(index) else {
                self.pending.push(COMPUTED_SCRIPT.to_owned());
                continue;
            };
            let Some((spec, _)) = case.filter(|(_, list)| *list == index) else {
                self.pending.push(source.to_owned());
                continue;
            };
            // Any other clause list raises before a body runs.
            let Ok(elements) = WordValueRules::of_profile(registry.profile()).split_list(source)
            else {
                continue;
            };
            let elements: Vec<&str> = elements.iter().map(AsRef::as_ref).collect();
            for clause in spec.inline_clauses(&elements, 0).unwrap_or_default() {
                self.pending
                    .extend(clause.body_index.map(|body| elements[body].to_owned()));
            }
        }
    }

    /// A coroutine's command runs directly above the global frame, though its
    /// name resolves where the coroutine is made.
    fn at_global_frame(&mut self, prefix: &CalledPrefix, namespace: &str) {
        for target in self.aliases.targets(&prefix.command, namespace) {
            let mut source = list_element(&tcl_syntax::naming::qualify("::", &target.command));
            for word in &target.prepended {
                source.push(' ');
                source.push_str(&list_element(word));
            }
            source.push_str(&prefix.arguments);
            let body = lower_frame_body(&source, self.registry).top_level;
            let span = tcl_lexer::Span::new(0, 0);
            self.called.push(Statement::UpFrame {
                span,
                frame_shift: 0,
                absolute: true,
                body,
                tokens: None,
            });
        }
    }
}

/// The value of each argument of `stmt` that substitutes nothing. A quoted
/// script with an escape in it (`if 1 "puts \$b"`) is as known as a braced one.
fn written_values(stmt: &Statement, registry: &CommandRegistry) -> Vec<Option<String>> {
    let (Statement::Call { tokens, .. } | Statement::Barrier { tokens, .. }) = stmt else {
        return Vec::new();
    };
    let Some(tokens) = tokens else {
        return Vec::new();
    };
    effective_command_arguments(
        tokens,
        &crate::dynamic_names::lexer_config_for(registry),
        WordValueRules::of_profile(registry.profile()),
    )
    .into_iter()
    .map(|word| match word {
        EffectiveInvocationWord::Literal(value) => Some(value),
        _ => None,
    })
    .collect()
}

/// Each argument of `stmt` as the segmenter spells it.
fn written_texts(stmt: &Statement) -> Vec<&str> {
    match stmt {
        Statement::Call { args, .. } | Statement::Barrier { args, .. } => {
            args.iter().map(String::as_str).collect()
        }
        _ => Vec::new(),
    }
}

/// Each argument as the registry reads it, a computed one as an empty word.
pub(super) fn spellings(arguments: InvocationArguments<'_>) -> Vec<&str> {
    (0..arguments.len())
        .map(|index| arguments.literal_at(index).unwrap_or_default())
        .collect()
}

/// A command an invocation calls through one of its command prefixes.
pub(crate) struct CalledPrefix {
    /// The prefix word: a command name, or a list of one and its arguments.
    command: String,
    /// The words after it, each led by a space, an unknown value as `$_`.
    arguments: String,
    /// The words of the invocation itself follow the prefix, which is then a
    /// command name even if it holds a space.
    is_name: bool,
    at_global_frame: bool,
}

impl CalledPrefix {
    pub(super) const fn at_global_frame(&self) -> bool {
        self.at_global_frame
    }

    pub(crate) fn script(&self) -> String {
        if self.is_name {
            list_element(&self.command) + &self.arguments
        } else {
            format!("{}{}", self.command, self.arguments)
        }
    }
}

/// The commands the invocation `head arguments` calls through its command
/// prefixes before it returns, and whether some prefix is computed.
pub(crate) fn called_prefixes(
    registry: &CommandRegistry,
    head: &str,
    arguments: InvocationArguments<'_>,
) -> (Vec<CalledPrefix>, bool) {
    let spellings = spellings(arguments);
    let surface = registry.own_surface_query();
    let mut computed = registry
        .get(head)
        .is_some_and(|spec| may_hold_prefix_option(spec.options, &spellings, arguments));
    let traits = registry.invocation_traits(head, &spellings, surface);
    let is_name = traits.contains(Traits::INVOKES_TRAILING_WORDS);
    let mut prefixes = Vec::new();
    for (index, appended) in registry.command_prefixes(head, &spellings) {
        if matches!(
            registry.script_timing(head, &spellings, index, surface),
            Some(ScriptTiming::Deferred | ScriptTiming::ReferenceOnly)
        ) {
            continue;
        }
        let Some(command) = arguments.literal_at(index) else {
            computed = true;
            continue;
        };
        let mut following = String::new();
        if is_name {
            for at in index + 1..arguments.len() {
                following.push(' ');
                match arguments.get(at) {
                    Some(InvocationWord::Literal(word)) => following.push_str(&list_element(word)),
                    Some(InvocationWord::Expanded) => following.push_str("{*}$_"),
                    _ => following.push_str("$_"),
                }
            }
        }
        for _ in 0..appended.max().unwrap_or(appended.min()) {
            following.push_str(" $_");
        }
        prefixes.push(CalledPrefix {
            command: command.to_owned(),
            arguments: following,
            is_name,
            at_global_frame: is_name && traits.contains(Traits::COROUTINE_PRIMITIVE),
        });
    }
    (prefixes, computed)
}

/// Whether a computed or expanded word of the invocation may be an option
/// whose value is a prefix called at once.
fn may_hold_prefix_option(
    options: &[OptionSpec],
    spellings: &[&str],
    arguments: InvocationArguments<'_>,
) -> bool {
    let takes_prefix = options.iter().any(|option| {
        option.value_role() == Some(ArgRole::CommandPrefix)
            && option.value_script_timing() != Some(ScriptTiming::Deferred)
    });
    if !takes_prefix {
        return false;
    }
    // The last word has no value after it, and the word after an option that
    // takes a value is that value.
    let may_be_option = |at: usize| {
        arguments.literal_at(at).is_none()
            && !at.checked_sub(1).is_some_and(|before| {
                options
                    .iter()
                    .any(|option| option.takes_value() && option.name == spellings[before])
            })
    };
    !arguments.has_exact_argv_len() || (0..arguments.len().saturating_sub(1)).any(may_be_option)
}
