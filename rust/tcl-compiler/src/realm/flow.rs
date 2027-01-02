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

//! The ordered walk behind [`CommandBindingRealm`]: which statements run, in
//! what order, and whether they are certain to.
//!
//! A statement at top level or in a `namespace eval` body runs once, where it
//! is written. So does one in a body its command always runs (`catch`, `try`,
//! `eval`, a branch or loop whose condition is constant). A body that may be
//! skipped states what its own heads see, and after it a binding it changed
//! is one of two. A procedure's body states nothing until it is called: its
//! effects then hold from the call, and its own heads read what its first
//! call finds, or the finished document when no call is seen.

use std::cell::RefCell;
use std::rc::Rc;

use rustc_hash::{FxHashMap, FxHashSet};
use tcl_registry::completion::CompletionCode;
use tcl_registry::frame_effect::FrameArgLayout;
use tcl_registry::registry::ExactInvocationCompletion;
use tcl_registry::{
    ArgRole, ClausePlan, ClauseTiming, CommandBindingDefinitionKind, CommandBindingTransition,
    CommandRegistry, LoopPhase, NamespaceTransition, NamespaceTransitionTarget, TransitionSubject,
};

use super::{
    CommandBindingRealm, FactBinding, ImportScan, ImportState, NamespaceScope, PathFact, Reading,
    View, alias_namespace, available_spec, command_slot, is_static_name, namespace_tree_contains,
    qualify_namespace, record_binding_transition, record_proc, static_subject,
    valid_irules_procedure_declaration,
};
use crate::alias::{command_table_transitions, is_current_interpreter};
use crate::segmenter::{SegmentedCommand, segment_commands_with_offset_and_config};
use crate::tcl_expr_eval::{
    Env, EnvValue, FoldPolicy, constant_condition, eval_tcl_expr_with_policy,
};
use crate::var_refs::command_subst_texts_with_config;

mod facts;
mod scripts;
mod values;
mod words;

/// How deep the scan follows bodies into one another, and how many procedure
/// calls it follows. Past either it states fewer facts, not wrong ones.
const MAX_BODY_DEPTH: u8 = 16;
const MAX_CALLS: u32 = 512;

/// How many of them may come from the values of variables.
const MAX_COMPUTED_CALLS: u32 = 128;

/// One procedure body of the document.
#[derive(Debug)]
pub(super) struct DeferredBody {
    start: u32,
    end: u32,
    /// The command table the body runs in, and that namespace's name.
    namespace: Option<u32>,
    namespace_name: String,
    /// How many facts its first call finds stated, `None` when no call is seen.
    pub(super) called: Option<u32>,
}

/// Where a fact is stated: for the document, or for the heads of one
/// procedure body. `at` replaces the statement's own offset when what runs is
/// written elsewhere.
#[derive(Debug, Clone, Copy)]
struct Reader {
    body: Option<u32>,
    at: Option<u32>,
}

/// Where the scan is.
#[derive(Debug, Default)]
pub(super) struct Cursor {
    /// The first is whose state the scan reads.
    readers: Vec<Reader>,
    /// The current command table, `None` at document level.
    pub(super) namespace: Option<u32>,
    /// How many bodies that may not run enclose the statement.
    branches: u32,
    /// The slots written since the outermost such body began, each with
    /// whether a definition wrote it.
    log: Vec<(Slot, bool)>,
    defining: bool,
}

/// A head spelling in one command table.
type Slot = (String, Option<u32>);

impl Cursor {
    pub(super) fn reads(&self, at: u32) -> (Option<u32>, u32) {
        self.readers
            .first()
            .map_or((None, at), |reader| (reader.body, reader.at.unwrap_or(at)))
    }

    pub(super) fn writes(
        &mut self,
        head: &str,
        scope: Option<u32>,
        from: u32,
    ) -> Vec<(Option<u32>, u32)> {
        if self.branches > 0 {
            self.log.push(((head.to_owned(), scope), self.defining));
        }
        self.readers
            .iter()
            .map(|reader| (reader.body, reader.at.unwrap_or(from)))
            .collect()
    }

    pub(super) const fn is_conditional(&self) -> bool {
        self.branches > 0
    }
}

/// Which abrupt completions something around a script stops, so that the
/// document runs on after them.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Stops {
    loops: bool,
    returns: bool,
    errors: bool,
}

impl Stops {
    const ALL: Self = Self {
        loops: true,
        returns: true,
        errors: true,
    };

    const fn stops(self, code: CompletionCode) -> bool {
        match code {
            CompletionCode::Ok => false,
            CompletionCode::Break | CompletionCode::Continue => self.loops,
            CompletionCode::Return => self.returns,
            _ => self.errors,
        }
    }
}

/// Whether what follows a statement in its script runs.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Next {
    Runs,
    /// Not where a condition stopped the script.
    MayRun,
    /// Not where an error stopped the script.
    MayFail,
    Never,
}

/// Where one pass over a script sits.
#[derive(Clone, Copy)]
struct Walk<'n> {
    /// Fully-qualified name of the namespace the script evaluates in, empty
    /// at document level.
    enclosing: &'n str,
    depth: u8,
    stops: Stops,
    /// The script is read at its own offsets and for the first time, so its
    /// bodies are regions of the document.
    placed: bool,
}

/// The bindings before a body that may not run.
struct Fork {
    log: usize,
    paths: usize,
    seq: u32,
    imports: Rc<ImportState>,
    procedures: Rc<Procedures>,
}

/// What such a body leaves.
struct Outcome {
    slots: FxHashMap<Slot, Option<FactBinding>>,
    paths: FxHashMap<u32, Vec<String>>,
    imports: Rc<ImportState>,
    procedures: Rc<Procedures>,
}

impl ImportState {
    /// Everything either path may have left.
    fn merge(&mut self, other: &Self) {
        for (slot, origin) in &other.imported {
            self.imported
                .entry(slot.clone())
                .or_insert_with(|| origin.clone());
        }
        self.defined.extend(other.defined.iter().cloned());
        for (namespace, patterns) in &other.export_patterns {
            match self.export_patterns.entry(namespace.clone()) {
                std::collections::hash_map::Entry::Vacant(entry) => {
                    entry.insert(patterns.clone());
                }
                std::collections::hash_map::Entry::Occupied(mut entry) => {
                    if let (Some(known), Some(more)) = (entry.get_mut(), patterns) {
                        for pattern in more {
                            if !known.contains(pattern) {
                                known.push(pattern.clone());
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The text of a script and the offset it starts at.
type Written<'s> = (&'s str, u32);

/// A body one invocation may run.
#[derive(Clone, Copy)]
struct Arm<'s> {
    /// `None` where the text is computed.
    script: Option<Written<'s>>,
    /// The word that holds it by itself.
    word: Option<usize>,
    /// Where the word or list element that holds it ends.
    end: u32,
    stops: Stops,
}

impl<'s> Arm<'s> {
    fn of_word(seg: &'s SegmentedCommand, word: usize, stops: Stops) -> Self {
        Self {
            script: script_of(seg, word),
            word: Some(word),
            end: seg.argv[word].span.end(),
            stops,
        }
    }
}

/// How far the choice between a command's selecting clauses has been read.
#[derive(Default)]
struct Selection<'s> {
    /// The bodies of which one may run.
    arms: Vec<Arm<'s>>,
    /// A clause is certain to be chosen, so no later one runs.
    closed: bool,
    /// A clause with a condition was read, so one without is the `else`.
    tested: bool,
}

/// What a call of a name may run.
#[derive(Clone, Default, PartialEq, Eq)]
struct Callees {
    /// The bodies of the procedures that may have the name, `None` for one
    /// that the scan can't read.
    bodies: Vec<Option<u32>>,
    /// The name may belong to another command, or to none.
    other: bool,
}

impl Callees {
    fn add(&mut self, more: &Self) {
        for body in &more.bodies {
            if !self.bodies.contains(body) {
                self.bodies.push(*body);
            }
        }
    }
}

/// The names that procedures may have, each with its namespace.
type Procedures = FxHashMap<(String, String), Callees>;

/// What either of two paths may have left.
fn either(one: &Rc<Procedures>, two: &Rc<Procedures>) -> Rc<Procedures> {
    if Rc::ptr_eq(one, two) {
        return Rc::clone(one);
    }
    let mut both = Procedures::clone(one);
    for (slot, callees) in &mut both {
        match two.get(slot) {
            Some(more) => {
                callees.add(more);
                callees.other |= more.other;
            }
            None => callees.other = true,
        }
    }
    for (slot, callees) in two.iter() {
        both.entry(slot.clone()).or_insert_with(|| Callees {
            other: true,
            ..callees.clone()
        });
    }
    Rc::new(both)
}

/// The scan of one document.
pub(super) struct Scan<'a> {
    map: CommandBindingRealm,
    imports: ImportScan,
    source: &'a str,
    config: tcl_lexer::LexerConfig,
    registry: &'a CommandRegistry,
    /// Whether bodies, calls and substitutions are followed.
    follows: bool,
    /// For a rewrite: what the values of variables may do.
    values: Values,
    /// The commands that change what a name reaches other than by defining it.
    mutators: Vec<Mutator>,
    /// The procedures in force.
    procedures: Rc<Procedures>,
    /// Every name a procedure body has been given.
    named: Vec<(String, u32)>,
    /// Whether a later pass over a loop body is being followed.
    repeating: bool,
    /// The bodies whose call changes a binding, and the names that call them.
    effective: FxHashSet<u32>,
    effective_names: Vec<String>,
    /// The commands that may change a binding, by the first word of their name.
    acting: FxHashMap<String, Acting>,
    /// The last part of every name a procedure has had.
    procedure_tails: FxHashSet<String>,
    active: Vec<u32>,
    calls: u32,
    /// What runs at a time the document does not show.
    later: Later,
    /// The namespaces whose frames are active, each with the number of the
    /// frame that holds its variables, and the deletions waiting for one of
    /// them to end.
    frames: Vec<(String, usize)>,
    dying: Vec<(usize, String)>,
    /// Variables just given a literal, by the statements immediately before.
    literals: Env,
    /// What the variables may hold, for a rewrite.
    variables: values::Variables,
    /// The parameters of the procedure with each body, each as written.
    parameters: FxHashMap<u32, Vec<String>>,
    /// The commands of each script followed, by its text and offset: a body is
    /// read again at every call.
    segmented: FxHashMap<String, Vec<(u32, Commands)>>,
    /// What the registry says of each statement.
    facts: FxHashMap<*const SegmentedCommand, facts::Facts>,
    /// Each condition, and its value where that is constant.
    conditions: FxHashMap<String, (crate::ExprNode, Option<bool>)>,
    /// What each command without variables gives, where that is constant.
    folded: RefCell<FxHashMap<String, Option<String>>>,
    /// What each call of a command such as `append` stores.
    stores: values::Stores,
    /// The scripts that each text substitutes.
    substitutes: FxHashMap<String, Rc<[Commands]>>,
}

type Commands = Rc<[SegmentedCommand]>;

/// The scripts that run at a time the document does not show, for a rewrite.
#[derive(Default)]
struct Later {
    /// Those registered so far, `None` for one whose text is computed.
    scripts: Vec<Option<(String, u32)>>,
    /// Which of them are made from the values of variables.
    built: FxHashSet<usize>,
    /// How many calls following them has taken.
    calls: u32,
    /// The same for what the values of variables give, which starts higher.
    computed_calls: u32,
    /// What [`Scan::news`] gave when every procedure was last followed.
    all_at: Option<u32>,
    /// The names and values that commands such as `proc $name …` had so far.
    computed: FxHashSet<String>,
    /// How many facts only said again what one of those had said.
    repeated: u32,
    /// Every procedure is being followed.
    following_all: bool,
    /// The scripts are being followed.
    following: bool,
    /// `Scan::calls` holds `calls`.
    counting: bool,
    /// How many scripts, procedures and names of those that change a binding
    /// there were when all were last read.
    read: (usize, usize, usize),
}

/// What the values of variables may do to the names of commands.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Values {
    Nothing,
    /// One may be a script that changes a binding, or the command that does.
    Scripts,
    /// One may also be the name that changes.
    Names,
}

/// The commands that may change a binding and whose names start alike.
#[derive(Default)]
struct Acting {
    /// By their place in `Scan::mutators`.
    mutators: Vec<usize>,
    /// Names of procedures.
    names: Vec<String>,
}

/// A command that rebinds names, or the subcommands of it that do.
struct Mutator {
    name: String,
    spec: &'static tcl_registry::CommandSpec,
    subcommands: Vec<&'static str>,
    /// It only defines, so it matters where it takes a registry command's name.
    defines: bool,
    reading: Reading,
}

impl Mutator {
    /// Whether `text` holds a call of this command that rebinds a name.
    fn acts_in(&self, text: &str, registry: &CommandRegistry) -> bool {
        mentions_word(text, &self.name, |rest| {
            self.acts_with(first_argument(rest), rest, registry)
        })
    }

    /// Whether a call with the words in `rest` may rebind a name, also where
    /// its first word is written elsewhere.
    fn may_act_with(&self, rest: &str, registry: &CommandRegistry) -> bool {
        let word = first_argument(rest);
        word.is_empty() || word.contains(['$', '\\']) || self.acts_with(word, rest, registry)
    }

    fn acts_with(&self, word: &str, rest: &str, registry: &CommandRegistry) -> bool {
        if self.defines {
            let computed = self.reading == Reading::Rewrites && computes_first_word(rest);
            return computed || registry.get(tcl_syntax::naming::key_tail(word)).is_some();
        }
        self.subcommands.is_empty()
            || self
                .spec
                .resolve_subcommand(word)
                .is_some_and(|sub| self.subcommands.contains(&sub.name))
    }
}

/// The commands `source` mentions that rebind a name, those that only define
/// one where a name they give is a registry command's.
fn mutators(registry: &CommandRegistry, source: &str, reading: Reading) -> Vec<Mutator> {
    let rebinds = |head: &str, first: Option<&str>| {
        (1..=4).any(|count| {
            let args: Vec<String> = first
                .into_iter()
                .chain(std::iter::repeat_n("x", count))
                .map(str::to_owned)
                .collect();
            let transitions = command_table_transitions(registry, head, &args);
            transitions
                .command_bindings()
                .any(|binding| !matches!(binding, CommandBindingTransition::Define { .. }))
                || transitions.namespace_transitions().any(|transition| {
                    matches!(
                        transition,
                        NamespaceTransition::Import { .. }
                            | NamespaceTransition::Forget { .. }
                            | NamespaceTransition::Delete { .. }
                            | NamespaceTransition::SetPath { .. }
                    )
                })
        })
    };
    let mut found: Vec<Mutator> = Vec::new();
    for &(name, spec) in registry.rebinding_commands() {
        if !mentions_word(source, name, |_| true) {
            continue;
        }
        let subcommands: Vec<&'static str> = spec
            .subcommands
            .iter()
            .filter(|sub| sub.states_table_effect() && rebinds(name, Some(sub.name)))
            .map(|sub| sub.name)
            .collect();
        if subcommands.is_empty() && !spec.subcommands.is_empty() {
            continue;
        }
        let defines = subcommands.is_empty() && !rebinds(name, None);
        let mutator = Mutator {
            name: name.to_owned(),
            spec,
            subcommands,
            defines,
            reading,
        };
        if !defines || mutator.acts_in(source, registry) {
            found.push(mutator);
        }
    }
    found
}

/// Whether `source` may give a command a name that it computes, such as
/// `rename $name …`.
pub(crate) fn may_rebind_a_computed_name(source: &str, registry: &CommandRegistry) -> bool {
    registry.rebinding_commands().iter().any(|&(name, spec)| {
        let defines = spec.subcommands.is_empty() && !takes_a_name_away(registry, name);
        mentions_word(source, name, |rest| {
            if defines {
                // `upvar $name x` computes the name of a variable.
                return computes_first_word(rest) && binds_a_command(registry, name);
            }
            let line = rest.split(['\n', ';']).next().unwrap_or_default();
            line.contains('$')
        })
    })
}

/// Whether `source` holds text that gives a command which `matches` to another
/// one or takes it away, for one that nothing seen to run does.
pub(crate) fn may_rebind_in_a_script(
    source: &str,
    registry: &CommandRegistry,
    matches: impl Fn(&str) -> bool,
) -> bool {
    registry.rebinding_commands().iter().any(|&(name, spec)| {
        let defines = spec.subcommands.is_empty() && !takes_a_name_away(registry, name);
        // The name a definition gives comes first, one that is taken away at
        // most after a subcommand, an interpreter and another name.
        let words = if defines { 1 } else { 4 };
        mentions_word(source, name, |rest| {
            let line = rest.split(['\n', ';', ']']).next().unwrap_or_default();
            let mut line = line.split_whitespace().take(words);
            line.any(|word| {
                let word = word.trim_matches(['{', '}', '"']);
                matches(tcl_syntax::naming::key_tail(word))
            }) && (!defines || binds_a_command(registry, name))
        })
    })
}

/// The first word of `rest` on its line, up to what may end it.
fn first_argument(rest: &str) -> &str {
    rest.trim_start_matches([' ', '\t'])
        .split(|c: char| c.is_whitespace() || "[]{}\";".contains(c))
        .next()
        .unwrap_or_default()
}

/// Whether the first word of `rest` substitutes a variable.
fn computes_first_word(rest: &str) -> bool {
    rest.split_whitespace()
        .next()
        .is_some_and(|word| !word.starts_with('{') && word.contains('$'))
}

/// Whether a call of `name` gives a command a name.
fn binds_a_command(registry: &CommandRegistry, name: &str) -> bool {
    (1..=4).any(|count| {
        let args = vec!["x".to_owned(); count];
        let transitions = command_table_transitions(registry, name, &args);
        transitions.command_bindings().next().is_some()
    })
}

/// Whether `name` does more than define a command.
fn takes_a_name_away(registry: &CommandRegistry, name: &str) -> bool {
    let args = ["x".to_owned(), "x".to_owned()];
    command_table_transitions(registry, name, &args)
        .command_bindings()
        .any(|binding| !matches!(binding, CommandBindingTransition::Define { .. }))
}

/// What follows the last colon of `name`.
fn last_part(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or_default()
}

/// `name` up to the first character that ends a word for [`mentions_word`].
fn first_word(name: &str) -> &str {
    let inside = |c: char| c.is_alphanumeric() || c == '_';
    name.split(|c| !inside(c)).next().unwrap_or_default()
}

/// Whether `text` holds `name` as a word whose following text `accepts`.
fn mentions_word<'t>(text: &'t str, name: &str, mut accepts: impl FnMut(&'t str) -> bool) -> bool {
    let inside = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(name).any(|(at, _)| {
        let rest = &text[at + name.len()..];
        !text[..at].ends_with(inside) && !rest.starts_with(inside) && accepts(rest)
    })
}

impl<'a> Scan<'a> {
    /// Scan the whole document. One that changes no binding costs one pass
    /// over its top-level statements.
    pub(super) fn document(
        source: &'a str,
        segments: &[SegmentedCommand],
        config: tcl_lexer::LexerConfig,
        registry: &'a CommandRegistry,
        reading: Reading,
    ) -> CommandBindingRealm {
        let mutators = mutators(registry, source, reading);
        if mutators.is_empty() {
            let map = Self::new(source, config, registry, Vec::new()).run(segments);
            if map.facts.is_empty() {
                return map;
            }
        }
        let mut scan = Self::new(source, config, registry, mutators);
        scan.follows = true;
        scan.map.reading = reading;
        scan.values = if reading == Reading::Reports {
            Values::Nothing
        } else if may_rebind_a_computed_name(source, registry) {
            Values::Names
        } else if scan.holds_a_command_elsewhere(segments) {
            Values::Scripts
        } else {
            Values::Nothing
        };
        scan.run(segments)
    }

    /// Whether the document names a command that changes a binding anywhere but
    /// at the head of a top-level statement, so that a variable may hold it.
    fn holds_a_command_elsewhere(&self, segments: &[SegmentedCommand]) -> bool {
        let heads: FxHashSet<usize> = segments
            .iter()
            .filter_map(|seg| Some(seg.argv.first()?.span.start() as usize))
            .collect();
        self.mutators.iter().any(|mutator| {
            let rebinds =
                !mutator.subcommands.is_empty() || binds_a_command(self.registry, &mutator.name);
            rebinds
                && mentions_word(self.source, &mutator.name, |rest| {
                    let end = self.source.len() - rest.len();
                    let at = end - mutator.name.len();
                    let qualified = self.source[..at].ends_with("::");
                    let head = heads.contains(&at) || qualified && heads.contains(&(at - 2));
                    !head && mutator.may_act_with(rest, self.registry)
                })
        })
    }

    fn new(
        source: &'a str,
        config: tcl_lexer::LexerConfig,
        registry: &'a CommandRegistry,
        mutators: Vec<Mutator>,
    ) -> Self {
        let cursor = Cursor {
            readers: vec![Reader {
                body: None,
                at: None,
            }],
            ..Cursor::default()
        };
        let mut acting: FxHashMap<String, Acting> = FxHashMap::default();
        for (at, mutator) in mutators.iter().enumerate() {
            let word = first_word(&mutator.name).to_owned();
            acting.entry(word).or_default().mutators.push(at);
        }
        Self {
            map: CommandBindingRealm {
                cursor: Some(cursor),
                ..CommandBindingRealm::default()
            },
            imports: ImportScan::default(),
            source,
            config,
            registry,
            follows: false,
            values: Values::Nothing,
            mutators,
            procedures: Rc::default(),
            named: Vec::new(),
            repeating: false,
            effective: FxHashSet::default(),
            effective_names: Vec::new(),
            acting,
            procedure_tails: FxHashSet::default(),
            active: Vec::new(),
            calls: 0,
            later: Later {
                computed_calls: MAX_CALLS - MAX_COMPUTED_CALLS,
                ..Later::default()
            },
            frames: Vec::new(),
            dying: Vec::new(),
            literals: Env::new(),
            variables: values::Variables::default(),
            parameters: FxHashMap::default(),
            segmented: FxHashMap::default(),
            facts: FxHashMap::default(),
            conditions: FxHashMap::default(),
            folded: RefCell::default(),
            stores: values::Stores::default(),
            substitutes: FxHashMap::default(),
        }
    }

    fn run(mut self, segments: &[SegmentedCommand]) -> CommandBindingRealm {
        self.script(
            segments,
            Walk {
                enclosing: "",
                depth: 0,
                stops: Stops::default(),
                placed: true,
            },
        );
        self.uncalled_bodies();
        let mut map = self.map;
        map.cursor = None;
        if map.facts.is_empty() {
            map.bodies.clear();
        }
        map.body_regions = body_regions(&map.bodies);
        map
    }

    fn commands(&mut self, text: &str, start: u32) -> Commands {
        let mut known = self.segmented.get(text).into_iter().flatten();
        if let Some((_, commands)) = known.find(|(at, _)| *at == start) {
            return Rc::clone(commands);
        }
        let commands: Commands =
            segment_commands_with_offset_and_config(text, start, self.config).into();
        self.segmented
            .entry(text.to_owned())
            .or_default()
            .push((start, Rc::clone(&commands)));
        commands
    }

    fn substituted_commands(&mut self, text: &str) -> Rc<[Commands]> {
        if let Some(scripts) = self.substitutes.get(text) {
            return Rc::clone(scripts);
        }
        let scripts: Rc<[Commands]> = command_subst_texts_with_config(text, self.config)
            .iter()
            .map(|script| self.commands(script, 0))
            .collect();
        self.substitutes
            .insert(text.to_owned(), Rc::clone(&scripts));
        scripts
    }

    fn cursor(&mut self) -> &mut Cursor {
        self.map.cursor.get_or_insert_default()
    }

    /// A body no call is seen for states what its own heads read.
    fn uncalled_bodies(&mut self) {
        let mut next = 0;
        while let Some(body) = self.map.bodies.get(next as usize) {
            if body.called.is_none() && self.changes_bindings(next) {
                let imports = Rc::clone(&self.imports.state);
                let procedures = Rc::clone(&self.procedures);
                let doubts = self.map.doubts.clone();
                let read = std::mem::take(&mut self.later.read);
                self.cursor().readers = vec![Reader {
                    body: Some(next),
                    at: None,
                }];
                self.with_arguments(Vec::new(), |scan| {
                    scan.body_of(next, Stops::default(), 0, true);
                });
                self.imports.state = imports;
                self.procedures = either(&procedures, &self.procedures);
                self.map.doubts = doubts;
                self.later.read = read;
            }
            next += 1;
        }
    }

    /// Record every command-binding fact the script `segments` states, and
    /// follow the bodies among them.
    ///
    /// A `proc format` inside `namespace eval n` is not a document-wide fact,
    /// but it is the binding every bare `format` in that namespace resolves
    /// to (tclsh 8.6.18 / 9.0.4: `namespace eval n {proc format {args}
    /// {return NS}; format %b 5}` answers `NS`).
    fn script(&mut self, segments: &[SegmentedCommand], walk: Walk<'_>) -> Next {
        let mut fork: Option<Fork> = None;
        let mut guarded = false;
        let mut next = Next::Runs;
        let mut end = 0;
        for seg in segments {
            if seg.texts.is_empty() {
                continue;
            }
            end = seg.span.end();
            match self.statement(seg, walk) {
                Next::Runs => {}
                may @ (Next::MayRun | Next::MayFail) => {
                    guarded |= may == Next::MayRun;
                    next = if guarded { Next::MayRun } else { may };
                    if fork.is_none() {
                        fork = Some(self.fork());
                    }
                }
                Next::Never => {
                    if next == Next::Runs {
                        next = Next::Never;
                    }
                    break;
                }
            }
        }
        if let Some(fork) = fork {
            let outcome = self.outcome(&fork, guarded);
            self.settle(fork, vec![outcome], true, end);
        }
        next
    }

    fn statement(&mut self, seg: &SegmentedCommand, walk: Walk<'_>) -> Next {
        let namespace = if walk.enclosing.is_empty() {
            "::"
        } else {
            walk.enclosing
        };
        let at = seg.argv[0].span.start();
        let follows = self.follows && walk.depth < MAX_BODY_DEPTH;
        if self.follows && !follows {
            self.too_deep(seg, walk);
        }
        if follows {
            self.substitutions(seg, walk, at);
        }
        let head = &seg.texts[0];
        let transitions = self.transitions(seg);
        let resolved = self.map.head_words(head, at).resolved.to_owned();
        if !self.cursor().is_conditional() {
            let resolved_transitions = (resolved != *head)
                .then(|| command_table_transitions(self.registry, &resolved, seg.args()));
            self.namespace_deletions(
                resolved_transitions.as_ref().unwrap_or(&*transitions),
                namespace,
                at,
            );
        }
        let procedures = Rc::clone(&self.procedures);
        let mut repeats = false;
        if transitions.command_bindings().next().is_some() {
            // A `proc` declaration is the one binding fact whose *validity*
            // is dialect-gated: iRules restricts `proc` to its shared
            // declaration surface, and a malformed body is not executable.
            let declares_valid_procedure =
                valid_irules_procedure_declaration(self.source, seg, self.registry);
            for transition in transitions.command_bindings() {
                self.rebind(namespace, transition, declares_valid_procedure, at);
                if declares_valid_procedure {
                    self.track_procedure(seg, namespace, transition, walk);
                }
            }
            repeats = self.computed_names(
                seg,
                (&transitions, namespace),
                declares_valid_procedure,
                walk,
            );
        }
        for transition in transitions.namespace_transitions() {
            self.namespace_transition(namespace, transition, at);
        }
        let same =
            Rc::ptr_eq(&procedures, &self.procedures) || repeats && procedures == self.procedures;
        if !same {
            self.run_later(0, seg, walk);
        }
        let next = if self.enter_namespace(seg, walk) || !follows {
            Next::Runs
        } else {
            self.bodies(seg, &resolved, walk)
        };
        self.track_literal(seg, &resolved);
        self.note_links(seg, &transitions, namespace);
        self.note_value(seg, &resolved, namespace);
        match self.completion(seg, &resolved, walk) {
            Some(Next::MayFail) if next == Next::MayRun => next,
            completion => completion.unwrap_or(next),
        }
    }

    fn rebind(
        &mut self,
        namespace: &str,
        transition: &CommandBindingTransition,
        declares_valid_procedure: bool,
        at: u32,
    ) {
        self.cursor().defining = matches!(
            transition,
            CommandBindingTransition::Define { .. } | CommandBindingTransition::Alias { .. }
        );
        self.imports.rebind(
            &mut self.map,
            namespace,
            transition,
            declares_valid_procedure,
            at,
        );
        record_binding_transition(
            &mut self.map,
            &self.imports.namespace_indices,
            namespace,
            transition,
            at,
            self.registry,
            declares_valid_procedure,
        );
        self.imports.refresh_imports_of(
            &mut self.map,
            namespace,
            transition,
            declares_valid_procedure,
            at,
        );
        self.cursor().defining = false;
    }

    fn namespace_deletions(
        &mut self,
        transitions: &tcl_registry::StateTransitions,
        namespace: &str,
        at: u32,
    ) {
        let (body, at) = self.cursor().reads(at);
        if body.is_some() {
            return;
        }
        for transition in transitions.namespace_transitions() {
            if let Some(deleted) = deleted_namespace(transition, namespace) {
                self.map.namespace_deletions.push((deleted, at));
            }
        }
    }

    fn namespace_transition(&mut self, namespace: &str, transition: &NamespaceTransition, at: u32) {
        match transition {
            NamespaceTransition::Import {
                namespace: NamespaceTransitionTarget::Current,
                patterns,
                force,
            } => self.imports.import(
                &mut self.map,
                self.registry,
                namespace,
                patterns,
                *force,
                at,
            ),
            NamespaceTransition::Forget {
                namespace: NamespaceTransitionTarget::Current,
                patterns,
            } => self.imports.forget(&mut self.map, namespace, patterns, at),
            NamespaceTransition::Export {
                namespace: NamespaceTransitionTarget::Current,
                patterns,
            } => self.imports.export(namespace, patterns),
            NamespaceTransition::SetPath {
                namespace: NamespaceTransitionTarget::Current,
                path,
            } => self.set_path(namespace, path, at),
            NamespaceTransition::Delete { .. } => {
                let Some(deleted) = deleted_namespace(transition, namespace) else {
                    return;
                };
                // Tcl keeps the commands of a namespace whose frame is active
                // until that frame returns.
                let active = self
                    .frames
                    .iter()
                    .position(|(frame, _)| namespace_tree_contains(&deleted, frame));
                match active {
                    Some(frame) => self.dying.push((frame, deleted)),
                    None => self.imports.delete_namespace(&mut self.map, &deleted, at),
                }
            }
            _ => {}
        }
    }

    fn set_path(&mut self, namespace: &str, path: &TransitionSubject, at: u32) {
        let Some(index) = self
            .map
            .open_namespace(&mut self.imports.namespace_indices, namespace)
        else {
            return;
        };
        let rules = tcl_syntax::word_rules::WordValueRules::from_config(&self.config);
        let entries: Vec<String> = path
            .literal()
            .and_then(|path| rules.split_list(path).ok())
            .unwrap_or_default()
            .iter()
            .map(|entry| tcl_syntax::naming::qualify(namespace, entry))
            .collect();
        self.state_path(index, &entries, false, at);
    }

    fn state_path(&mut self, namespace: u32, entries: &[String], uncertain: bool, at: u32) {
        let seq = self.map.stated;
        self.map.stated += 1;
        for reader in self.cursor().readers.clone() {
            self.map.paths.push(PathFact {
                namespace,
                from: reader.at.unwrap_or(at),
                body: reader.body,
                seq,
                entries: entries.to_vec(),
                conditional: uncertain,
            });
        }
    }

    /// Remember what a call to a procedure runs.
    fn track_procedure(
        &mut self,
        seg: &SegmentedCommand,
        namespace: &str,
        transition: &CommandBindingTransition,
        walk: Walk<'_>,
    ) {
        let slot = |name: &TransitionSubject| {
            static_subject(name).and_then(|name| command_slot(namespace, name))
        };
        match transition {
            CommandBindingTransition::Define { name, kind } => {
                let Some(slot) = slot(name) else { return };
                let body = match *kind {
                    CommandBindingDefinitionKind::Procedure if walk.placed => {
                        self.place_body(seg, &slot.0, namespace)
                    }
                    CommandBindingDefinitionKind::Procedure => self
                        .placed_body(seg, &slot.0)
                        .or_else(|| self.written_body(seg, &slot.0, namespace)),
                    _ => None,
                };
                if let Some(body) = body {
                    self.note_parameters(seg, body);
                }
                self.name_bodies(&[body], &slot.1);
                let callees = Callees {
                    bodies: vec![body],
                    other: false,
                };
                self.set_procedure(slot, callees);
            }
            CommandBindingTransition::Move { from, to } => {
                let moved =
                    slot(from).and_then(|from| Rc::make_mut(&mut self.procedures).remove(&from));
                if let (Some(taken), Some(callees)) = (slot(to), moved) {
                    // The procedure takes the name as its definition would.
                    if !callees.other {
                        record_proc(
                            &mut self.map,
                            &self.imports.namespace_indices,
                            namespace,
                            to,
                            seg.argv[0].span.start(),
                            self.registry,
                        );
                    }
                    self.name_bodies(&callees.bodies, &taken.1);
                    self.set_procedure(taken, callees);
                }
            }
            CommandBindingTransition::Delete { name, .. } => {
                if let Some(slot) = slot(name) {
                    Rc::make_mut(&mut self.procedures).remove(&slot);
                }
            }
            CommandBindingTransition::Alias {
                source_interpreter,
                alias,
                target_interpreter,
                target,
                ..
            } => {
                if !is_current_interpreter(source_interpreter) {
                    return;
                }
                let Some(name) = static_subject(alias) else {
                    return;
                };
                let Some(taken) = command_slot(alias_namespace(namespace, name), name) else {
                    return;
                };
                let runs = static_subject(target)
                    .filter(|_| is_current_interpreter(target_interpreter))
                    .and_then(|target| self.callees(target, "::"));
                if let Some(callees) = runs {
                    self.name_bodies(&callees.bodies, &taken.1);
                    self.set_procedure(taken, callees);
                } else {
                    Rc::make_mut(&mut self.procedures).remove(&taken);
                }
            }
            CommandBindingTransition::Unknown { .. } => {}
        }
    }

    fn set_procedure(&mut self, slot: (String, String), callees: Callees) {
        let tail = last_part(&slot.1);
        if !self.procedure_tails.contains(tail) {
            self.procedure_tails.insert(tail.to_owned());
        }
        Rc::make_mut(&mut self.procedures).insert(slot, callees);
    }

    /// A call of `name` runs one of `bodies` from here on.
    fn name_bodies(&mut self, bodies: &[Option<u32>], name: &str) {
        for &body in bodies.iter().flatten() {
            self.named.push((name.to_owned(), body));
            if self.changes_bindings(body) {
                self.name_effective(body, name);
            }
        }
    }

    /// The body that an earlier pass over this definition placed.
    fn placed_body(&self, seg: &SegmentedCommand, holder: &str) -> Option<u32> {
        let (text, start) = script_word(seg, 3)?;
        let end = start + u32::try_from(text.len()).ok()?;
        let found = self.map.bodies.iter().position(|body| {
            body.start == start && body.end == end && body.namespace_name == holder
        })?;
        u32::try_from(found).ok()
    }

    fn place_body(&mut self, seg: &SegmentedCommand, holder: &str, namespace: &str) -> Option<u32> {
        let (text, start) = script_word(seg, 3).filter(|_| seg.texts.len() == 4)?;
        let end = start + u32::try_from(text.len()).ok()?;
        if self.source.get(start as usize..end as usize) != Some(text) {
            return None;
        }
        self.add_body((start, end), holder, namespace)
    }

    /// The body of a procedure that a script built at run time defines, where
    /// the document holds it as a braced word.
    fn written_body(
        &mut self,
        seg: &SegmentedCommand,
        holder: &str,
        namespace: &str,
    ) -> Option<u32> {
        if !self.reads_values() || seg.texts.len() != 4 {
            return None;
        }
        let text = literal_word(seg, 3).filter(|text| self.acts(text))?;
        let braced = |at: &usize| {
            self.source[..*at].ends_with('{') && self.source[at + text.len()..].starts_with('}')
        };
        let mut places = self.source.match_indices(text).map(|(at, _)| at);
        let start = u32::try_from(places.find(braced)?).ok()?;
        let end = start + u32::try_from(text.len()).ok()?;
        let known = self.map.bodies.iter().position(|body| {
            body.start == start && body.end == end && body.namespace_name == holder
        });
        match known {
            Some(body) => u32::try_from(body).ok(),
            None => self.add_body((start, end), holder, namespace),
        }
    }

    fn add_body(&mut self, (start, end): (u32, u32), holder: &str, namespace: &str) -> Option<u32> {
        let index = u32::try_from(self.map.bodies.len()).ok()?;
        let scope = if holder == "::" && namespace == "::" {
            None
        } else {
            self.map
                .open_namespace(&mut self.imports.namespace_indices, holder)
        };
        if holder != namespace
            && let Some(namespace) = scope
        {
            self.map.namespaces.push(NamespaceScope {
                namespace,
                start,
                end,
            });
        }
        self.map.bodies.push(DeferredBody {
            start,
            end,
            namespace: scope,
            namespace_name: holder.to_owned(),
            called: None,
        });
        Some(index)
    }

    /// Whether a call of `body` may change what a name reaches.
    fn changes_bindings(&mut self, body: u32) -> bool {
        if self.effective.contains(&body) {
            return true;
        }
        let changes = self.body_text(body).is_some_and(|text| self.acts(text));
        if changes {
            self.effective.insert(body);
        }
        changes
    }

    /// Whether a body that names no procedure which changes a binding may still
    /// call one, as `$command` does.
    fn may_hide_a_call(&self) -> bool {
        self.map.reading == Reading::Rewrites
            && !self.later.following_all
            && (self.variables.hold_a_change || !self.effective_names.is_empty())
    }

    /// A call of `name` now changes a binding, and so may a body that has it.
    fn name_effective(&mut self, body: u32, name: &str) {
        self.effective.insert(body);
        if self.effective_names.iter().any(|known| known == name) {
            return;
        }
        self.effective_names.push(name.to_owned());
        let acting = self.acting.entry(first_word(name).to_owned());
        acting.or_default().names.push(name.to_owned());
        let waiting: Vec<(String, u32)> = self
            .named
            .iter()
            .filter(|(_, body)| !self.effective.contains(body))
            .cloned()
            .collect();
        // Each was read for the mutators and the names before this one when it
        // was placed or when that name was added.
        for (tail, body) in waiting {
            let calls = self
                .body_text(body)
                .is_some_and(|text| mentions_word(text, name, |_| true));
            if calls || self.effective.contains(&body) {
                self.name_effective(body, &tail);
            }
        }
    }

    fn body_text(&self, body: u32) -> Option<&'a str> {
        let body = self.map.bodies.get(body as usize)?;
        self.source.get(body.start as usize..body.end as usize)
    }

    /// Follow a `namespace eval` body, which always runs.
    ///
    /// Recognition is the registry's [`AnalyserHookId::NamespaceEval`] stamp
    /// on the resolved subcommand, never the head spelling. A computed
    /// namespace word, or a body that is not a single braced word, abstains:
    /// the script Tcl runs is not one this scan can read.
    ///
    /// [`AnalyserHookId::NamespaceEval`]: tcl_registry::hooks::AnalyserHookId::NamespaceEval
    fn enter_namespace(&mut self, seg: &SegmentedCommand, walk: Walk<'_>) -> bool {
        if walk.depth >= MAX_BODY_DEPTH || seg.texts.len() < 3 {
            return false;
        }
        let evaluates_in_namespace = available_spec(self.registry, &seg.texts[0])
            .and_then(|spec| spec.resolve_subcommand(&seg.texts[1]))
            .and_then(|sub| sub.analyser_hook)
            == Some(tcl_registry::hooks::AnalyserHookId::NamespaceEval);
        if !evaluates_in_namespace {
            return false;
        }
        let script = match self.map.reading {
            Reading::Reports => script_word(seg, 3),
            Reading::Rewrites => script_of(seg, 3),
        };
        let name = is_static_name(&seg.texts[2])
            .then(|| qualify_namespace(walk.enclosing, &seg.texts[2]))
            .flatten();
        let (4, Some((text, start)), Some(name)) = (seg.texts.len(), script, &name) else {
            self.computed_in_namespace(seg, name.as_deref(), walk);
            return true;
        };
        let end = start + u32::try_from(text.len()).unwrap_or(0);
        let Some(namespace) = self
            .map
            .open_namespace(&mut self.imports.namespace_indices, name)
        else {
            return true;
        };
        if walk.placed {
            self.map.namespaces.push(NamespaceScope {
                namespace,
                start,
                end,
            });
        }
        let inner = self.commands(text, start);
        self.in_frame(name, Some(namespace), end, |scan| {
            scan.script(
                &inner,
                Walk {
                    enclosing: name,
                    depth: walk.depth + 1,
                    ..walk
                },
            );
        });
        true
    }

    /// Run `body` in a frame of namespace `name`, which ends at `end`.
    fn in_frame(
        &mut self,
        name: &str,
        namespace: Option<u32>,
        end: u32,
        body: impl FnOnce(&mut Self),
    ) {
        let outer = std::mem::replace(&mut self.cursor().namespace, namespace);
        self.frames
            .push((name.to_owned(), self.variables.current()));
        body(self);
        self.frames.pop();
        let depth = self.frames.len();
        let (dead, dying) = std::mem::take(&mut self.dying)
            .into_iter()
            .partition(|(frame, _)| *frame >= depth);
        self.dying = dying;
        for (_, deleted) in dead {
            self.imports.delete_namespace(&mut self.map, &deleted, end);
        }
        self.cursor().namespace = outer;
    }

    /// Follow the command substitutions of the words `seg` evaluates.
    fn substitutions(&mut self, seg: &SegmentedCommand, walk: Walk<'_>, at: u32) {
        for (word, text) in seg.texts.iter().enumerate() {
            if seg.argv[word].kind != tcl_lexer::TokenType::Str {
                self.substituted(text, walk, at);
            }
        }
    }

    fn substituted(&mut self, text: &str, walk: Walk<'_>, at: u32) {
        if !text.contains('[') || walk.depth >= MAX_BODY_DEPTH {
            return;
        }
        let readers = self.cursor().readers.clone();
        for reader in &mut self.cursor().readers {
            reader.at.get_or_insert(at);
        }
        for inner in self.substituted_commands(text).iter() {
            self.script(
                inner,
                Walk {
                    depth: walk.depth + 1,
                    placed: false,
                    ..walk
                },
            );
        }
        self.cursor().readers = readers;
    }

    /// Follow what `seg`, whose head is `resolved` here, runs in this frame.
    fn bodies(&mut self, seg: &SegmentedCommand, resolved: &str, walk: Walk<'_>) -> Next {
        let namespace = if walk.enclosing.is_empty() {
            "::"
        } else {
            walk.enclosing
        };
        let mut resolved = resolved;
        let given = self.given_head(seg);
        let head = given.as_deref().unwrap_or(&seg.texts[0]);
        let callees = self.callees(head, namespace);
        if given.is_none() || callees.is_none() {
            self.computed_command(seg, walk);
        }
        if given.is_none() && !is_static_name(head) {
            self.any_procedure(seg, walk);
        }
        if let Some(callees) = callees {
            self.call_any(&callees, seg, walk);
            if !callees.other {
                return Next::Runs;
            }
            if resolved.is_empty() {
                resolved = &seg.texts[0];
            }
        }
        let args: Vec<&str> = seg.args().iter().map(String::as_str).collect();
        if resolved.is_empty() || available_spec(self.registry, resolved).is_none() {
            return Next::Runs;
        }
        if let Some(plan) = self
            .registry
            .clause_plan(resolved, &args)
            .filter(|plan| plan.defect.is_none())
        {
            return self.clauses(seg, &plan, walk);
        }
        if let Some(next) = self.case_list(seg, resolved, &args, walk) {
            return next;
        }
        self.register(seg, resolved, walk);
        let rewrites = self.map.reading == Reading::Rewrites;
        if rewrites && self.lambda(seg, resolved, &args, walk) {
            return Next::Runs;
        }
        let effect = self
            .registry
            .get(resolved)
            .and_then(|spec| spec.frame_effect);
        match effect {
            Some(effect)
                if effect.layout == FrameArgLayout::ScriptInCurrentFrame && args.len() == 1 =>
            {
                self.body(seg, 1, walk)
            }
            Some(effect)
                if rewrites
                    && matches!(
                        effect.layout,
                        FrameArgLayout::ScriptInCurrentFrame
                            | FrameArgLayout::ScriptInSelectedFrame
                    ) =>
            {
                self.in_selected_frame(seg, &args, effect, walk);
                Next::Runs
            }
            _ => Next::Runs,
        }
    }

    /// What a call of `head` may run: `None` where no procedure has the name.
    fn callees(&self, head: &str, namespace: &str) -> Option<Callees> {
        let tail = last_part(head);
        let mut imported = self.imports.state.imported.keys();
        let known = self.procedure_tails.contains(tail)
            || imported.any(|(_, name)| last_part(name) == tail);
        if self.procedures.is_empty() || !known || !is_static_name(head) {
            return None;
        }
        let mut found: Option<Callees> = None;
        for namespace in [namespace, "::"] {
            let Some(mut slot) = command_slot(namespace, head) else {
                continue;
            };
            for _ in 0..MAX_BODY_DEPTH {
                let Some(origin) = self.imports.state.imported.get(&slot) else {
                    break;
                };
                slot = origin.clone();
            }
            let Some(callees) = self.procedures.get(&slot) else {
                continue;
            };
            let known = found.get_or_insert_default();
            known.add(callees);
            known.other = callees.other;
            if !callees.other {
                break;
            }
        }
        found
    }

    /// Follow a call that runs one of `callees`: what each leaves may hold
    /// from here on.
    fn call_any(&mut self, callees: &Callees, seg: &SegmentedCommand, walk: Walk<'_>) {
        if let ([body], false) = (&callees.bodies[..], callees.other) {
            if let Some(body) = body {
                self.call(*body, seg, walk);
            }
            return;
        }
        let at = seg.argv[0].span.start();
        let fork = self.fork();
        let mut outcomes = Vec::with_capacity(callees.bodies.len());
        for &body in callees.bodies.iter().flatten() {
            if !outcomes.is_empty() {
                self.rewind(&fork, at);
            }
            self.call(body, seg, walk);
            outcomes.push(self.outcome(&fork, false));
        }
        let skips = callees.other || callees.bodies.contains(&None);
        self.settle(fork, outcomes, skips, at);
    }

    /// Follow a call of `body`: its effects hold from here on.
    fn call(&mut self, body: u32, seg: &SegmentedCommand, walk: Walk<'_>) {
        let at = seg.argv[0].span.start();
        let stated = self.map.stated;
        let first =
            self.cursor().reads(at).0.is_none() && self.map.bodies[body as usize].called.is_none();
        if first {
            self.map.bodies[body as usize].called = Some(stated);
        }
        if self.active.contains(&body) {
            return;
        }
        if self.reads_values() && !self.variables.hold_a_change {
            self.variables.hold_a_change = seg.args().iter().any(|text| self.rebinds_in(text));
        }
        if !self.changes_bindings(body) && !self.may_hide_a_call() {
            return;
        }
        if self.calls >= MAX_CALLS {
            self.map.cut_off |= self.changes_bindings(body);
            self.doubt_arguments(seg, body);
            self.read_all(seg, walk);
            return;
        }
        self.calls += 1;
        let readers = self.cursor().readers.clone();
        for reader in &mut self.cursor().readers {
            reader.at.get_or_insert(at);
        }
        if first {
            self.cursor().readers.push(Reader {
                body: Some(body),
                at: None,
            });
        }
        let stops = Stops {
            loops: walk.stops.errors,
            returns: true,
            errors: walk.stops.errors,
        };
        let arguments = self.arguments(seg, body);
        self.with_arguments(arguments, |scan| {
            scan.body_of(body, stops, walk.depth, first);
        });
        self.cursor().readers = readers;
    }

    fn body_of(&mut self, body: u32, stops: Stops, depth: u8, first: bool) {
        let Some(text) = self.body_text(body) else {
            return;
        };
        let DeferredBody {
            start,
            end,
            namespace,
            ref namespace_name,
            ..
        } = self.map.bodies[body as usize];
        let name = namespace_name.clone();
        let inner = self.commands(text, start);
        self.active.push(body);
        self.in_frame(&name, namespace, end, |scan| {
            scan.script(
                &inner,
                Walk {
                    enclosing: &name,
                    depth: depth + 1,
                    stops,
                    placed: first,
                },
            );
        });
        self.active.pop();
    }

    fn body(&mut self, seg: &SegmentedCommand, word: usize, walk: Walk<'_>) -> Next {
        let Some(script) = script_of(seg, word) else {
            self.computed_script(seg, word, walk);
            return Next::Runs;
        };
        self.written(script, walk)
    }

    /// Follow a script that runs in this frame.
    fn written(&mut self, (text, start): Written<'_>, walk: Walk<'_>) -> Next {
        self.literals.clear();
        let inner = self.commands(text, start);
        self.script(
            &inner,
            Walk {
                depth: walk.depth + 1,
                ..walk
            },
        )
    }

    /// Follow the clauses of `seg` in the order they run.
    fn clauses(&mut self, seg: &SegmentedCommand, plan: &ClausePlan, walk: Walk<'_>) -> Next {
        let at = seg.argv[0].span.start();
        let word = |clause: &tcl_registry::ResolvedClause, role| {
            clause.operand(role).map(|index| index + 1)
        };
        self.note_loop(seg, plan, walk.enclosing);
        let mut next = Next::Runs;
        let mut selection = Selection::default();
        let mut fixtures: Vec<usize> = Vec::new();
        let mut repeats = plan
            .clauses
            .iter()
            .filter(|clause| clause.operand(ArgRole::LoopVarList).is_some())
            .filter_map(|clause| word(clause, ArgRole::Value))
            .any(|index| literal_word(seg, index).is_some_and(|list| !list.trim().is_empty()))
            .then_some(true);
        for clause in &plan.clauses {
            let body = word(clause, ArgRole::Body);
            let test = word(clause, ArgRole::Expr);
            // The test of a loop is a clause of its own.
            if let (Some(test), None) = (test, body) {
                self.substituted(&seg.texts[test], walk, at);
                repeats = self.condition(seg, test);
                continue;
            }
            if clause.timing != ClauseTiming::Selected && !selection.arms.is_empty() {
                let arms = std::mem::take(&mut selection.arms);
                next = self.choose(seg, arms, true, walk, next);
            }
            if clause.timing == ClauseTiming::Selected {
                let holds = self.selects(seg, test, clause.is_default, &mut selection, walk);
                next = self.selected(seg, body, holds, &mut selection, walk, next);
                continue;
            }
            let Some(body) = body else { continue };
            match clause.timing {
                ClauseTiming::Selected => {}
                ClauseTiming::Always => next = later(next, self.body(seg, body, walk)),
                ClauseTiming::Protected => {
                    let stops = Stops::ALL;
                    self.body(seg, body, Walk { stops, ..walk });
                }
                ClauseTiming::LoopFixture(LoopPhase::Init) => {
                    self.body(seg, body, walk);
                }
                ClauseTiming::LoopFixture(LoopPhase::Next) => fixtures.push(body),
                ClauseTiming::PerIteration => {
                    self.iteration(seg, body, repeats, &mut fixtures, walk, next);
                }
            }
        }
        if !selection.arms.is_empty() {
            next = self.choose(seg, selection.arms, true, walk, next);
        }
        next
    }

    /// Whether a selecting clause is certain to be chosen or refused once it
    /// is reached; `None` when neither is known.
    fn selects(
        &mut self,
        seg: &SegmentedCommand,
        test: Option<usize>,
        is_default: bool,
        selection: &mut Selection<'_>,
        walk: Walk<'_>,
    ) -> Option<bool> {
        if selection.closed {
            return Some(false);
        }
        let Some(test) = test else {
            return (is_default || selection.tested).then_some(true);
        };
        if selection.arms.is_empty() {
            self.substituted(&seg.texts[test], walk, seg.argv[0].span.start());
        }
        selection.tested = true;
        self.condition(seg, test)
    }

    /// Follow the body of a selecting clause that is certain to run, or keep
    /// it as one of the bodies that may.
    fn selected<'s>(
        &mut self,
        seg: &'s SegmentedCommand,
        body: Option<usize>,
        holds: Option<bool>,
        selection: &mut Selection<'s>,
        walk: Walk<'_>,
        next: Next,
    ) -> Next {
        if holds == Some(false) {
            return next;
        }
        let stops = walk.stops;
        let certain = holds == Some(true);
        selection.closed = certain;
        if certain && selection.arms.is_empty() {
            return body.map_or(next, |word| later(next, self.body(seg, word, walk)));
        }
        selection
            .arms
            .extend(body.map(|word| Arm::of_word(seg, word, stops)));
        if certain {
            let arms = std::mem::take(&mut selection.arms);
            return self.choose(seg, arms, false, walk, next);
        }
        next
    }

    /// Follow one pass of a loop body, then the scripts that run between
    /// passes.
    fn iteration(
        &mut self,
        seg: &SegmentedCommand,
        body: usize,
        repeats: Option<bool>,
        fixtures: &mut Vec<usize>,
        walk: Walk<'_>,
        next: Next,
    ) {
        let stops = Stops {
            loops: true,
            ..walk.stops
        };
        let before = Rc::clone(&self.procedures);
        let ran = match repeats {
            Some(true) => self.body(seg, body, Walk { stops, ..walk }),
            Some(false) => return,
            None => {
                self.choose(seg, vec![Arm::of_word(seg, body, stops)], true, walk, next);
                Next::MayRun
            }
        };
        for word in fixtures.drain(..) {
            if ran == Next::Runs {
                self.body(seg, word, walk);
            } else {
                let stops = walk.stops;
                self.choose(seg, vec![Arm::of_word(seg, word, stops)], true, walk, next);
            }
        }
        if !self.repeating && !Rc::ptr_eq(&before, &self.procedures) {
            self.repeating = true;
            self.next_pass(seg, body, Walk { stops, ..walk });
            self.repeating = false;
        }
    }

    /// Follow a later pass of a loop body, whose calls may run the procedures
    /// that the pass before defined.
    fn next_pass(&mut self, seg: &SegmentedCommand, body: usize, walk: Walk<'_>) {
        let end = seg.span.end();
        let readers = self.cursor().readers.clone();
        for reader in &mut self.cursor().readers {
            reader.at.get_or_insert(end);
        }
        let fork = self.fork();
        self.body(
            seg,
            body,
            Walk {
                placed: false,
                ..walk
            },
        );
        let outcome = self.outcome(&fork, false);
        self.settle(fork, vec![outcome], true, end);
        self.cursor().readers = readers;
    }

    /// Follow bodies of which one runs, or `skips` none.
    fn choose(
        &mut self,
        seg: &SegmentedCommand,
        arms: Vec<Arm<'_>>,
        skips: bool,
        walk: Walk<'_>,
        before: Next,
    ) -> Next {
        let outer = walk.stops;
        let fork = self.fork();
        let mut outcomes = Vec::with_capacity(arms.len());
        let mut end = seg.span.end();
        let mut next = before;
        for arm in arms {
            if let Some((_, start)) = arm.script
                && !outcomes.is_empty()
            {
                // Ahead of what the first command of the body reads.
                self.rewind(&fork, start.saturating_sub(1));
            }
            let walk = Walk {
                stops: arm.stops,
                ..walk
            };
            let ran = if let Some(script) = arm.script {
                self.written(script, walk)
            } else {
                if let Some(word) = arm.word {
                    self.computed_script(seg, word, walk);
                } else {
                    self.any_procedure(seg, walk);
                }
                Next::Runs
            };
            if ran != Next::Runs && arm.stops == outer {
                next = Next::MayRun;
            }
            end = end.max(arm.end);
            outcomes.push(self.outcome(&fork, true));
        }
        self.settle(fork, outcomes, skips, end);
        next
    }

    fn fork(&mut self) -> Fork {
        self.cursor().branches += 1;
        Fork {
            log: self.cursor().log.len(),
            paths: self.map.paths.len(),
            seq: self.map.stated,
            imports: Rc::clone(&self.imports.state),
            procedures: Rc::clone(&self.procedures),
        }
    }

    /// The binding of `slot` in its own table, before the fact `seq`.
    fn binding(&self, (head, scope): &Slot, seq: u32) -> Option<FactBinding> {
        let body = self
            .map
            .cursor
            .as_ref()
            .and_then(|cursor| cursor.readers.first())
            .and_then(|reader| reader.body);
        let latest = |body: Option<u32>| {
            self.map
                .facts
                .get(head)?
                .iter()
                .rfind(|fact| fact.scope == *scope && fact.body == body && fact.seq < seq)
        };
        latest(body)
            .or_else(|| latest(None))
            .map(|fact| fact.binding)
            .filter(|binding| *binding != FactBinding::Vacated)
    }

    /// What a body leaves. `guarded` where a condition written around it may
    /// ask whether the command exists.
    fn outcome(&mut self, fork: &Fork, guarded: bool) -> Outcome {
        let written: FxHashMap<Slot, bool> =
            self.cursor().log[fork.log..].iter().cloned().collect();
        let slots = written
            .into_iter()
            .map(|(slot, defines)| {
                // A guarded definition of a command the release has is a
                // stand-in for it, so the name keeps the command's meaning.
                let before = self.binding(&slot, fork.seq);
                let quiet = self.map.reading == Reading::Reports;
                let binding = if quiet && guarded && defines && before.is_none() {
                    None
                } else {
                    self.binding(&slot, u32::MAX)
                };
                (slot, binding)
            })
            .collect();
        let paths = self.map.paths[fork.paths..]
            .iter()
            .map(|path| (path.namespace, path.entries.clone()))
            .collect();
        Outcome {
            slots,
            paths,
            imports: Rc::clone(&self.imports.state),
            procedures: Rc::clone(&self.procedures),
        }
    }

    /// Return to the bindings before the body just followed.
    fn rewind(&mut self, fork: &Fork, at: u32) {
        let written: FxHashSet<Slot> = self.cursor().log[fork.log..]
            .iter()
            .map(|(slot, _)| slot.clone())
            .collect();
        for slot in sorted(written) {
            let before = self.binding(&slot, fork.seq);
            self.set(&slot, before, at);
        }
        self.imports.state = Rc::clone(&fork.imports);
        self.procedures = Rc::clone(&fork.procedures);
    }

    fn set(&mut self, slot: &Slot, binding: Option<FactBinding>, at: u32) {
        if self.binding(slot, u32::MAX) != binding {
            let binding = binding.unwrap_or(FactBinding::Vacated);
            self.map.record_in_scope(&slot.0, binding, at, slot.1);
        }
    }

    /// Join what each of the bodies leaves, and the bindings before them when
    /// all may be `skipped`.
    fn settle(&mut self, fork: Fork, outcomes: Vec<Outcome>, skipped: bool, at: u32) {
        let slots: FxHashSet<Slot> = outcomes
            .iter()
            .flat_map(|outcome| outcome.slots.keys().cloned())
            .collect();
        for slot in sorted(slots) {
            let before = self.binding(&slot, fork.seq);
            let mut left: Vec<Option<FactBinding>> = outcomes
                .iter()
                .map(|outcome| outcome.slots.get(&slot).copied().unwrap_or(before))
                .chain(skipped.then_some(before))
                .collect();
            left.dedup();
            let joined = self.join(&slot, before, &left, at);
            self.set(&slot, joined, at);
        }
        let mut paths: FxHashMap<u32, Vec<String>> = FxHashMap::default();
        for (namespace, entries) in outcomes.iter().flat_map(|outcome| &outcome.paths) {
            paths
                .entry(*namespace)
                .or_default()
                .extend(entries.iter().cloned());
        }
        for (namespace, entries) in paths {
            self.state_path(namespace, &entries, true, at);
        }
        let left = outcomes
            .iter()
            .map(|outcome| &outcome.procedures)
            .chain(skipped.then_some(&fork.procedures))
            .cloned()
            .reduce(|one, two| either(&one, &two));
        if let Some(procedures) = left {
            self.procedures = procedures;
        }
        let mut states = outcomes
            .into_iter()
            .map(|outcome| outcome.imports)
            .chain(skipped.then_some(fork.imports));
        if let Some(mut state) = states.next() {
            for other in states {
                if !Rc::ptr_eq(&state, &other) {
                    Rc::make_mut(&mut state).merge(&other);
                }
            }
            self.imports.state = state;
        }
        let cursor = self.cursor();
        cursor.branches -= 1;
        if cursor.branches == 0 {
            cursor.log.clear();
        }
    }

    /// One binding for a slot that several paths `left` as they did. A path
    /// on which the command is gone runs nothing, so it does not count.
    fn join(
        &self,
        (head, scope): &Slot,
        before: Option<FactBinding>,
        left: &[Option<FactBinding>],
        at: u32,
    ) -> Option<FactBinding> {
        let mut alive = left
            .iter()
            .copied()
            .filter(|binding| *binding != Some(FactBinding::Deleted));
        let Some(first) = alive.next() else {
            return Some(FactBinding::Deleted);
        };
        if alive.clone().all(|binding| binding == first) {
            return first;
        }
        // What a lookup that finds nothing here goes on to find.
        let beyond = scope.and_then(|_| self.global(head, at)).or_else(|| {
            available_spec(self.registry, head)
                .map(tcl_registry::model::SpecKey::new)
                .map(FactBinding::Spec)
        });
        if beyond.is_none() && (first.is_none() || alive.any(|binding| binding.is_none())) {
            return before;
        }
        let mut found = left
            .iter()
            .copied()
            .filter(|binding| *binding != Some(FactBinding::Deleted))
            .map(|binding| binding.or(beyond));
        let one = found.next().flatten();
        if found.all(|binding| binding == one) {
            return first;
        }
        Some(FactBinding::Ambiguous)
    }

    fn global(&self, head: &str, at: u32) -> Option<FactBinding> {
        let view = self.map.view(at);
        self.map.latest_fact(
            self.map.facts.get(head)?,
            None,
            View {
                namespace: None,
                ..view
            },
        )
    }

    /// Whether the condition in `word` holds, where that is constant.
    fn condition(&mut self, seg: &SegmentedCommand, word: usize) -> Option<bool> {
        let text = literal_word(seg, word)?;
        let policy = FoldPolicy::from_registry(self.registry);
        if !self.conditions.contains_key(text) {
            let expr = crate::parse_expr_for_profile(text, self.registry.profile());
            let constant = constant_condition(&expr, policy);
            self.conditions.insert(text.to_owned(), (expr, constant));
        }
        let (expr, constant) = &self.conditions[text];
        constant.or_else(|| {
            if self.literals.is_empty() {
                return None;
            }
            eval_tcl_expr_with_policy(expr, &self.literals, policy).map(|value| value.is_truthy())
        })
    }

    /// Keep the literals the statements just before a loop gave its variables.
    fn track_literal(&mut self, seg: &SegmentedCommand, resolved: &str) {
        let assigns = seg.texts.len() == 3
            && self.registry.get(resolved).is_some_and(|spec| {
                spec.assigns_variable_at == Some(0) && spec.subcommands.is_empty()
            });
        match (literal_word(seg, 1), literal_word(seg, 2)) {
            (Some(name), Some(value)) if self.follows && assigns => {
                let number = value.parse().ok().filter(|n: &i64| n.to_string() == value);
                let value = number.map_or_else(|| EnvValue::Str(value.to_owned()), EnvValue::Int);
                self.literals.insert(name.to_owned(), value);
            }
            _ => self.literals.clear(),
        }
    }

    /// Whether `seg` itself completes abruptly in a way something around it
    /// stops.
    fn completion(
        &mut self,
        seg: &SegmentedCommand,
        resolved: &str,
        walk: Walk<'_>,
    ) -> Option<Next> {
        if walk.stops == Stops::default() {
            return None;
        }
        let exact = self.exact_completion(seg, resolved);
        match exact {
            Some(ExactInvocationCompletion::Tcl(CompletionCode::Ok)) => None,
            Some(ExactInvocationCompletion::Tcl(code)) => {
                walk.stops.stops(code).then_some(Next::Never)
            }
            Some(ExactInvocationCompletion::ProcessExit) => Some(Next::Never),
            None => walk.stops.errors.then_some(Next::MayFail),
        }
    }
}

const fn later(before: Next, after: Next) -> Next {
    match before {
        Next::Runs => after,
        _ => before,
    }
}

fn sorted(slots: FxHashSet<Slot>) -> Vec<Slot> {
    let mut slots: Vec<Slot> = slots.into_iter().collect();
    slots.sort();
    slots
}

/// The namespace `transition` deletes, when it names one other than `::`.
fn deleted_namespace(transition: &NamespaceTransition, namespace: &str) -> Option<String> {
    let NamespaceTransition::Delete {
        namespace: NamespaceTransitionTarget::Named(name),
    } = transition
    else {
        return None;
    };
    qualify_namespace(namespace, static_subject(name)?).filter(|deleted| deleted != "::")
}

/// The text of a braced script word and the offset it starts at. Braces carry
/// it literally, so its length gives the end of the region it covers.
fn script_word(seg: &SegmentedCommand, word: usize) -> Option<(&str, u32)> {
    let token = seg.argv.get(word)?;
    (token.kind == tcl_lexer::TokenType::Str && seg.single_token_word.get(word) == Some(&true))
        .then(|| {
            (
                seg.texts[word].as_str(),
                token.span.start() + u32::from(token.content_offset),
            )
        })
}

/// The script in `word`, where its text is not computed.
fn script_of(seg: &SegmentedCommand, word: usize) -> Option<Written<'_>> {
    script_word(seg, word).or_else(|| plain_script(seg, word))
}

/// The script of a word without braces, such as `change` in `catch change`.
fn plain_script(seg: &SegmentedCommand, word: usize) -> Option<(&str, u32)> {
    let text = literal_word(seg, word)?;
    let token = seg.argv[word];
    Some((text, token.span.start() + u32::from(token.content_offset)))
}

/// A word whose value is its text.
fn literal_word(seg: &SegmentedCommand, word: usize) -> Option<&str> {
    use tcl_lexer::TokenType;
    let token = seg.argv.get(word)?;
    let text = seg.texts.get(word)?;
    (seg.single_token_word.get(word) == Some(&true)
        && (token.kind == TokenType::Str || token.kind == TokenType::Esc && !text.contains('\\')))
    .then_some(text)
}

/// The innermost body from each offset where that changes. Bodies nest and
/// never overlap.
fn body_regions(bodies: &[DeferredBody]) -> Vec<(u32, Option<u32>)> {
    let mut order: Vec<(u32, &DeferredBody)> = (0..).zip(bodies).collect();
    order.sort_by_key(|(_, body)| (body.start, std::cmp::Reverse(body.end)));
    let mut regions = Vec::with_capacity(order.len() * 2);
    let mut open: Vec<(u32, u32)> = Vec::new();
    let close = |open: &mut Vec<(u32, u32)>, regions: &mut Vec<_>, until: u32| {
        while let Some((_, end)) = open.pop_if(|(_, end)| *end <= until) {
            regions.push((end, open.last().map(|(body, _)| *body)));
        }
    };
    for (index, body) in order {
        close(&mut open, &mut regions, body.start);
        regions.push((body.start, Some(index)));
        open.push((index, body.end));
    }
    close(&mut open, &mut regions, u32::MAX);
    regions
}

#[cfg(test)]
mod tests {
    use super::super::{CommandBindingRealm, RealmBinding, document_realm_bindings};

    // The bindings below are those of tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and
    // 9.1.0 (`namespace path` from 8.5).

    fn map_for(src: &str) -> CommandBindingRealm {
        document_realm_bindings(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            tcl_registry::model::ingress::static_context_for("tcl").commands(),
        )
    }

    /// What the last `format` of `src` resolves to, empty when rebound.
    fn last_format(src: &str) -> String {
        let at = u32::try_from(src.rfind("format").expect("a use")).expect("small");
        map_for(src).resolve("format", at).spec_name().to_owned()
    }

    const LIB: &str = "namespace eval lib {proc format args {}; namespace export format}\n";

    /// `body` in each container a statement is certain to run in.
    fn containers(body: &str) -> [String; 10] {
        [
            body.to_owned(),
            format!("catch {{{body}}}"),
            format!("if {{[catch {{{body}}}]}} {{puts no}}"),
            format!("eval {{{body}}}"),
            format!("if {{1}} {{{body}}}"),
            format!("if {{0}} {{puts no}} else {{{body}}}"),
            format!("foreach i {{1}} {{{body}}}"),
            format!("set i 0\nwhile {{$i < 1}} {{{body}; incr i}}"),
            format!("for {{set i 0}} {{$i < 1}} {{incr i}} {{{body}}}"),
            format!("proc go {{}} {{{body}}}\nputs [go]"),
        ]
    }

    #[test]
    fn a_body_that_always_runs_changes_what_a_name_reaches_3114_3115() {
        for body in containers("namespace eval n {namespace import ::lib::format}") {
            let src = format!("{LIB}{body}\nnamespace eval n {{format x}}");
            assert_eq!(last_format(&src), "", "{src}");
        }
        for change in [
            "namespace delete ::lib",
            "namespace eval n {namespace forget ::lib::format}",
            "rename ::n::format {}",
            "rename ::lib::format {}",
        ] {
            for body in containers(change) {
                let src = format!(
                    "{LIB}namespace eval n {{namespace import ::lib::format}}\n{body}\nnamespace eval n {{format x}}"
                );
                assert_eq!(last_format(&src), "format", "{src}");
            }
        }
    }

    /// Joining the paths of each `if` must not double the export patterns,
    /// which would exhaust memory long before the last one.
    #[test]
    fn joining_many_paths_keeps_one_export_pattern_3114() {
        let guards = "if {$x} {set y 1}\n".repeat(64);
        let src = format!("{LIB}{guards}namespace import -force ::lib::format\nformat x");
        assert_eq!(last_format(&src), "", "{src}");
    }

    #[test]
    fn a_body_that_may_not_run_leaves_either_binding_3114_3115() {
        let import = "namespace eval n {namespace import ::lib::format}";
        for (before, body, bound) in [
            ("", format!("if {{$x}} {{{import}}}"), false),
            ("", format!("if {{$x}} {{puts a}} else {{{import}}}"), false),
            ("", format!("while {{$x}} {{{import}}}"), false),
            (
                "",
                format!("catch {{package require lib; {import}}}"),
                false,
            ),
            (
                "",
                format!("foreach i $l {{if {{$i}} break; {import}}}"),
                false,
            ),
            ("", format!("foreach i {{1 2}} {{break; {import}}}"), true),
            ("", format!("if {{0}} {{{import}}}"), true),
            (import, "if {$x} {namespace delete ::lib}".to_owned(), false),
            (
                import,
                "proc go {} {namespace delete ::lib}".to_owned(),
                false,
            ),
            (
                "",
                format!("if {{$x}} {{{import}}} else {{{import}}}"),
                false,
            ),
        ] {
            let src = format!("{LIB}{before}\n{body}\nnamespace eval n {{format x}}");
            let expected = if bound { "format" } else { "" };
            assert_eq!(last_format(&src), expected, "{src}");
        }
    }

    /// `if {[info commands lassign] eq ""} {proc lassign …}` supplies the
    /// release's own command, so the name keeps its meaning.
    #[test]
    fn a_guarded_stand_in_keeps_the_command_it_stands_for() {
        let src = "if {[info commands lassign] eq {}} {proc lassign {l args} {}}\nlassign {a} b";
        let map = map_for(src);
        let call = u32::try_from(src.rfind("lassign").expect("a call")).expect("small");
        assert_eq!(map.resolve("lassign", call).spec_name(), "lassign");
        assert_eq!(
            map.resolve_unpositioned("lassign"),
            RealmBinding::Command("lassign")
        );
    }

    /// `proc p {} {proc format …}` takes the name for the rest of the body,
    /// and for the document once `p` has run.
    #[test]
    fn a_definition_inside_a_procedure_takes_the_name_3007() {
        for (call, expected) in [("", "format"), ("p\n", "")] {
            let src = format!(
                "proc p {{}} {{format a; proc format args {{}}; format b}}\n{call}format c"
            );
            let map = map_for(&src);
            let at =
                |needle: &str| u32::try_from(src.find(needle).expect("a call")).expect("small");
            assert_eq!(map.resolve("format", at("format a;")).spec_name(), "format");
            assert!(map.resolve("format", at("format b")).is_rebound());
            assert_eq!(last_format(&src), expected, "{src}");
        }
    }

    /// Tcl looks in the namespace first, so removing its own `format` leaves
    /// the built-in one to answer.
    #[test]
    fn removing_a_namespace_command_uncovers_the_global_one_3007() {
        let shadow = "proc format args {}";
        for (body, expected) in [
            (format!("{shadow}; rename format {{}}"), "format"),
            (format!("{shadow}; rename format other"), "format"),
            (shadow.to_owned(), ""),
            ("rename format {}".to_owned(), ""),
            (format!("if $c {{{shadow}}}; rename format {{}}"), ""),
        ] {
            for src in [
                format!("namespace eval n {{{body}; format x}}"),
                format!("namespace eval n {{proc p {{}} {{{body}; format x}}}}"),
                format!("namespace eval n {{proc p {{}} {{{body}; format x}}\np}}"),
            ] {
                assert_eq!(last_format(&src), expected, "{src}");
            }
        }
    }

    #[test]
    fn a_procedure_body_reads_what_its_first_call_finds_3115() {
        let go = "proc go {} {format x}\n";
        let import = "namespace import ::lib::format\n";
        for (rest, expected) in [
            (format!("{import}puts [go]"), ""),
            (import.to_owned(), ""),
            (format!("puts [go]\n{import}go"), "format"),
        ] {
            let src = format!("{LIB}namespace eval n {{\n{go}{rest}\n}}");
            let at = u32::try_from(src.find("format x").expect("the call")).expect("small");
            assert_eq!(
                map_for(&src).resolve("format", at).spec_name(),
                expected,
                "{src}"
            );
        }
        // Its own statements are read in order, whether or not it is called.
        for call in ["", "\ngo"] {
            let src = format!("{LIB}proc go {{}} {{format a; rename format {{}}; format x}}{call}");
            let map = map_for(&src);
            let at =
                |needle: &str| u32::try_from(src.find(needle).expect("a call")).expect("small");
            assert_eq!(map.resolve("format", at("format a;")).spec_name(), "format");
            assert!(map.resolve("format", at("format x")).is_rebound());
        }
    }

    #[test]
    fn reexports_and_namespace_paths_are_followed_3115() {
        for src in [
            "namespace eval n {namespace import ::lib::format; namespace export format}\n\
             namespace eval m {namespace import ::n::format; format x}",
            "namespace eval n {namespace path ::lib; format x}",
            "namespace eval n {namespace eval in {proc format args {}}; namespace path in; format x}",
        ] {
            assert_eq!(last_format(&format!("{LIB}{src}")), "", "{src}");
        }
        let src = "namespace eval n {namespace path ::lib; namespace path {}; format x}";
        assert_eq!(last_format(&format!("{LIB}{src}")), "format");
    }

    #[test]
    fn a_forced_import_replaces_the_definition_it_meets_3101() {
        let src = format!(
            "{LIB}namespace eval n {{proc format args {{}}; namespace import -force ::lib::format; \
             namespace forget ::lib::format; namespace import ::lib::format; format x}}"
        );
        assert_eq!(last_format(&src), "");
    }

    #[test]
    fn a_deleted_namespace_keeps_its_commands_while_its_frame_is_active_3101() {
        let inside = "namespace eval n {proc format args {}; namespace delete ::n; format x}";
        assert_eq!(last_format(inside), "");
        let after = format!("{inside}\nnamespace eval n {{format x}}");
        assert_eq!(last_format(&after), "format");
    }
    /// Each body is read once, so what a call does must still follow the
    /// procedure its name reaches at that call.
    #[test]
    fn a_call_runs_the_procedure_its_name_reaches_then() {
        let chain = "proc q {} {}\nproc p {} {q}\np\n";
        let taker = "proc q {} {proc format args {}}";
        for (rest, expected) in [
            (String::new(), "format"),
            (format!("{taker}\np"), ""),
            (format!("{taker}\nproc q {{}} {{}}\np"), "format"),
            (format!("{taker}\nrename q {{}}\ncatch p"), "format"),
            (format!("if {{$x}} {{{taker}}}\np"), ""),
            (format!("if {{$x}} {{puts a}} else {{{taker}}}\np"), ""),
            (format!("catch {{{taker}}}\np"), ""),
            (format!("proc go {{}} {{{taker}}}\ngo\np"), ""),
            (format!("foreach i {{1 2}} {{{taker}}}\np"), ""),
            (
                format!("{taker}\nrename q old\nproc q {{}} {{}}\np"),
                "format",
            ),
            (format!("{taker}\nif {{$x}} {{proc q {{}} {{}}}}\np"), ""),
            (
                format!("{taker}\nif {{$x}} {{puts a}} else {{proc q {{}} {{}}}}\np"),
                "",
            ),
            (
                format!("if {{$x}} {{{taker}}} else {{proc q {{}} {{}}}}\np"),
                "",
            ),
            (
                format!("if {{$x}} {{proc q {{}} {{}}}} else {{{taker}}}\np"),
                "",
            ),
            (
                format!("{taker}\nif {{$x}} {{rename q {{}}}}\ncatch {{p}}"),
                "",
            ),
            (format!("{taker}\nif {{$x}} {{rename q {{}}}}\ncatch p"), ""),
            (format!("{taker}\ncatch p"), ""),
            (format!("{taker}\ncatch \"list a; p\""), ""),
            (format!("{taker}\ncatch {{puts a; p}}"), ""),
            (format!("catch {{puts a; {taker}}}\np"), ""),
            (
                format!("{taker}\nif {{$x}} {{interp alias {{}} q {{}} list}}\np"),
                "",
            ),
            (
                format!("{taker}\nforeach i [lrepeat $x 1] {{proc q {{}} {{}}}}\np"),
                "",
            ),
            (
                format!("{taker}\nproc go {{}} {{if {{$::x}} {{proc q {{}} {{}}}}}}\ngo\np"),
                "",
            ),
            (
                format!("{taker}\nif {{$x}} {{proc q {{}} {{}}}}\nproc q {{}} {{}}\np"),
                "format",
            ),
            (
                "if {$x} {proc q {} {list a}} else {proc q {} {}}\np".to_owned(),
                "format",
            ),
            (format!("{taker}\nrename q old\nproc q {{}} {{old}}\np"), ""),
            (format!("foreach i {{1 2}} {{p; {taker}}}"), ""),
            (format!("while {{$x}} {{p; {taker}}}"), ""),
            (
                format!("foreach i {{1 2}} {{proc q {{}} {{}}; p; {taker}}}"),
                "format",
            ),
        ] {
            let src = format!("{chain}{rest}\nformat x");
            assert_eq!(last_format(&src), expected, "{src}");
        }
    }

    /// Two procedures with one body text act in their own namespaces.
    #[test]
    fn equal_bodies_act_where_each_is_written() {
        let body = "{proc h {} {proc format args {}}}";
        for (space, expected) in [("a", ""), ("b", "format")] {
            let src = format!(
                "namespace eval a {body}\nnamespace eval b {body}\na::h\na::h\nnamespace eval {space} {{format x}}"
            );
            assert_eq!(last_format(&src), expected, "{src}");
        }
    }
}
