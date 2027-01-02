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

//! Where a text can go: into variables, parameters and results, and from there
//! into a word that names or runs something.
//!
//! A variable is one node for each procedure, or one for the program when
//! some code links it to another frame. Where the code doesn't say it, the
//! answer errs towards "it can reach it".

use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};

use tcl_compiler::alias::moved_command;
use tcl_compiler::signature_scan::params::parse_param_list;
use tcl_compiler::var_scoping::is_scope_alias_call;
use tcl_lexer::{Span, TokenType};
use tcl_registry::completion::CompletionCode;
use tcl_registry::definer::MemberKind;
use tcl_registry::hooks::{AnalyserHookId, InlineCodegenHookId, LoweringHookId};
use tcl_registry::invocation_words::InvocationArguments;
use tcl_registry::registry::ExactInvocationCompletion;
use tcl_registry::value_transfer::completion::ReturnDecoding;
use tcl_registry::{ArgRole, CommandRegistry, Traits};
use tcl_syntax::naming::key_tail;

use super::glued::lists_the_name;
use super::leftovers::{Scan, is_object_word};
use super::ordinary::{PathEnd, UsedFrame};
use super::program::{Kind, Program, Statement};
use crate::member_sites::contains;

/// A procedure or method: its file, and where its body starts.
pub(super) type Scope = (usize, u32);

/// The code outside of all procedures.
pub(super) const TOP: Scope = (usize::MAX, 0);

#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) enum Node {
    /// The value of one word: file, statement, word.
    Word(usize, usize, usize),
    /// A variable by the last part of its name; without a scope it is one for
    /// the program.
    Variable(Option<Scope>, String),
    /// The variables that a statement with a computed name writes: file,
    /// statement.
    Written(usize, usize),
    /// The same for one that only reads them.
    Read(usize, usize),
    /// The parameters of the procedures that a computed head can call.
    Called(usize, usize),
    /// What the procedure or method returns.
    Returned(Scope),
    /// What some procedure or method returns.
    SomeReturned,
    /// What the bodies of a command give: file, statement.
    Body(usize, usize),
    /// What a `return` gives: file, statement.
    Left(usize, usize),
    /// What a script gives that is no body of a command.
    Script,
    /// The parameters of the methods, for a method name that is computed.
    SomeParameter,
    /// A word that names or runs what it holds.
    Used,
    /// Names of the renamed kind that a command gives: `info procs`.
    Listed,
    /// Any name that a command such as `info vars` gives.
    AnyVariable,
    /// The same for `info procs`.
    AnyCommand,
    /// What the statement compares: file, statement.
    Compared(usize, usize),
    /// Gets the value of each of these variables. A name that can be any name
    /// goes through one such node, so that the graph stays small.
    FromEach(Group),
    /// Gives its value to each of these variables.
    ToEach(Group),
    /// Gives its value to each parameter of each procedure.
    ToEachParameter,
    /// Nothing gets it.
    Nowhere,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Group {
    /// The variables that every frame can use.
    Shared,
    All,
}

impl Group {
    const EVERY: [Self; 2] = [Self::Shared, Self::All];

    fn has(self, scope: Option<Scope>) -> bool {
        self == Self::All || scope.is_none_or(|scope| scope == TOP)
    }
}

/// Which of the numbered names a text can hold.
enum Names {
    All,
    Some(Vec<bool>),
}

impl Names {
    fn has(&self, name: usize) -> bool {
        match self {
            Self::All => true,
            Self::Some(names) => names[name],
        }
    }
}

/// The edges of a [`Flow`] both ways, by the numbers of their nodes.
struct Sources<'f> {
    /// The names of the variables and procedures. No other name matters.
    known: HashMap<&'f str, usize>,
    numbers: HashMap<&'f Node, usize>,
    nodes: Vec<&'f Node>,
    into: Vec<Vec<usize>>,
    out_of: Vec<Vec<usize>>,
    /// The names that each node writes itself.
    names: Vec<Vec<usize>>,
    /// The nodes that any name can reach.
    unlimited: Vec<bool>,
    always_named: Vec<bool>,
    /// The edges that the flow doesn't have yet.
    new: Vec<(usize, usize)>,
}

impl<'f> Sources<'f> {
    fn of(flow: &'f Flow<'_, '_>, sites: &'f [Site]) -> Self {
        let mut known = HashMap::new();
        for name in flow.named() {
            let next = known.len();
            known.entry(name).or_insert(next);
        }
        let mut always_named = vec![false; known.len()];
        for (name, number) in &known {
            always_named[*number] = flow.always_named.contains(name);
        }
        let mut all = Self {
            known,
            numbers: HashMap::new(),
            nodes: Vec::new(),
            into: Vec::new(),
            out_of: Vec::new(),
            names: Vec::new(),
            unlimited: Vec::new(),
            always_named,
            new: Vec::new(),
        };
        for (from, targets) in &flow.edges {
            let from = all.number(flow.program, from);
            for to in targets {
                let to = all.number(flow.program, to);
                all.into[to].push(from);
                all.out_of[from].push(to);
            }
        }
        for site in sites {
            all.number(flow.program, &site.name);
            all.number(flow.program, &site.node);
        }
        for any in [Node::AnyVariable, Node::AnyCommand] {
            if let Some(any) = all.numbers.get(&any) {
                all.can_be_any_name(*any);
            }
        }
        all
    }

    fn number(&mut self, program: &Program<'_>, node: &'f Node) -> usize {
        if let Some(number) = self.numbers.get(node) {
            return *number;
        }
        let names = match node {
            Node::Word(file, statement, word) => {
                let command = &program.files[*file].statements[*statement].command;
                names_in(&command.texts[*word], command.argv[*word].kind)
                    .filter_map(|name| self.known.get(name).copied())
                    .collect()
            }
            _ => Vec::new(),
        };
        let number = self.nodes.len();
        self.numbers.insert(node, number);
        self.nodes.push(node);
        self.names.push(names);
        self.into.push(Vec::new());
        self.out_of.push(Vec::new());
        self.unlimited.push(false);
        number
    }

    fn can_be_any_name(&mut self, start: usize) {
        let mut open = vec![start];
        while let Some(node) = open.pop() {
            if !std::mem::replace(&mut self.unlimited[node], true) {
                open.extend(&self.out_of[node]);
            }
        }
    }

    fn link(&mut self, from: usize, to: usize) {
        self.new.push((from, to));
        self.into[to].push(from);
        self.out_of[from].push(to);
        if self.unlimited[from] {
            self.can_be_any_name(to);
        }
    }

    /// The names in all texts that can reach the node.
    fn names_reaching(&self, end: &Node) -> Names {
        let end = self.numbers[end];
        if self.unlimited[end] {
            return Names::All;
        }
        let mut names = self.always_named.clone();
        let mut seen = vec![false; self.nodes.len()];
        seen[end] = true;
        let mut open = vec![end];
        while let Some(node) = open.pop() {
            for name in &self.names[node] {
                names[*name] = true;
            }
            for from in &self.into[node] {
                if !std::mem::replace(&mut seen[*from], true) {
                    open.push(*from);
                }
            }
        }
        Names::Some(names)
    }

    fn only(&self, name: &str) -> Names {
        let mut names = vec![false; self.known.len()];
        if let Some(number) = self.known.get(name) {
            names[*number] = true;
        }
        Names::Some(names)
    }

    /// Joins the site with the node, or the node with the site, or both.
    fn join(&mut self, site: &Site, node: usize, (gets, gives): (bool, bool)) {
        let own = self.numbers[&site.node];
        if gets {
            self.link(node, own);
        }
        if gives {
            self.link(own, node);
        }
    }
}

/// The words of a definition, and code whose own words are read apart.
const DEFINING: [ArgRole; 3] = [ArgRole::Name, ArgRole::ParamList, ArgRole::Body];

pub(super) const WRITTEN: [ArgRole; 3] =
    [ArgRole::VarWrite, ArgRole::VarCell, ArgRole::LoopVarList];

#[derive(Clone)]
pub(super) struct Callable<'p> {
    pub(super) name: &'p str,
    pub(super) scope: Scope,
    pub(super) parameters: Vec<String>,
}

/// A statement that writes the variable `name`.
pub(super) struct Write {
    pub(super) file: usize,
    pub(super) statement: usize,
    pub(super) name: String,
    /// The word that is the value.
    pub(super) value: Option<usize>,
}

/// How many ways from a computed name to a variable or procedure are followed.
/// Each takes about 600 bytes.
const MOST_PAIRS: usize = if cfg!(test) { 2_000 } else { 2_000_000 };

/// A computed name of a variable or of a command.
struct Site {
    node: Node,
    /// The word or variable whose value is the name.
    name: Node,
    /// The name's last part, if only the namespace is computed.
    last_part: Option<String>,
    reach: Reach,
}

/// Which variables a computed name can find.
enum Reach {
    /// The ones that every frame can use.
    Shared,
    /// Those, and the ones of this procedure.
    Of(Scope),
    /// Also the ones of a calling frame.
    Callers,
}

impl Reach {
    fn has(&self, scope: Option<Scope>) -> bool {
        match (self, scope) {
            (_, None) | (Self::Callers, _) => true,
            (Self::Of(own), Some(scope)) => *own == scope,
            (Self::Shared, Some(scope)) => scope == TOP,
        }
    }

    /// The largest group that is a part of it.
    fn group(&self) -> Group {
        match self {
            Self::Callers => Group::All,
            Self::Shared | Self::Of(_) => Group::Shared,
        }
    }
}

/// The words that name or run something in the frame of a renamed variable.
#[derive(Default)]
struct FrameUses {
    own: HashSet<Node>,
    /// The ones that a procedure uses in the frame of its caller.
    near: HashSet<Node>,
}

/// Which procedures each body can call, by the names in its texts.
#[derive(Default)]
struct Calls<'p> {
    names: HashMap<Scope, &'p str>,
    said: HashMap<Scope, HashSet<&'p str>>,
    /// The bodies that run a value.
    runs: HashSet<Scope>,
    /// The names in texts that such a value can hold.
    as_text: HashSet<&'p str>,
    /// The names in scripts for the frame of a caller.
    anywhere: HashSet<&'p str>,
    runs_anywhere: bool,
}

/// A place on the way of a text to such a word.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Step {
    node: Node,
    /// The variable or the alias before it.
    from: Option<Node>,
    /// Another procedure gave it to a parameter, so it is a name in the frame
    /// of that one.
    is_foreign: bool,
}

/// Which variables get the value of another one from a statement.
enum Passage {
    All,
    None,
    Alias {
        alias: Alias,
        from_a_local: bool,
        from_a_caller: bool,
    },
}

/// What `upvar` joins.
struct Alias {
    own: Scope,
    /// The other variable is one of the calling frame.
    is_next: bool,
    /// Without one that is computed.
    locals: Option<Vec<String>>,
}

impl Alias {
    fn is_local(&self, node: &Node) -> bool {
        matches!(node, Node::Variable(scope, name)
            if scope.is_none_or(|scope| scope == self.own)
                && (self.locals.as_ref()).is_none_or(|locals| locals.contains(name)))
    }
}

struct PathEnds {
    words: HashSet<Node>,
    /// A path in a text that can run later takes each value.
    is_anything: bool,
}

pub(super) struct Flow<'p, 'a> {
    pub(super) program: &'p Program<'a>,
    pub(super) procedures: HashMap<&'p str, Vec<Callable<'p>>>,
    /// Constructors have no name.
    pub(super) methods: Vec<Callable<'p>>,
    /// By the last part of the variable's name.
    pub(super) writes: HashMap<String, Vec<Write>>,
    /// The names that a body links to a variable elsewhere.
    pub(super) links: HashSet<(usize, Scope, String)>,
    /// The parameters that hold the name of a variable of the caller.
    by_name: HashSet<(usize, Scope, String)>,
    /// The statement and the word that each nested statement stands in.
    pub(super) places: Vec<HashMap<usize, (usize, usize)>>,
    /// The bodies of each file.
    bodies: Vec<Vec<Span>>,
    /// The names of variables that another frame can use.
    pub(super) shared: HashSet<String>,
    /// The ones that a procedure links with `global` or `variable`.
    pub(super) linked: HashSet<(Scope, String)>,
    /// The words of definitions and traces, whose way isn't followed.
    always_named: HashSet<&'p str>,
    sites: Vec<Site>,
    /// The ones that make variables from the keys of a value, as `dict with`
    /// does.
    by_key: HashSet<Node>,
    /// The words that can be a command that something runs later, or that gets
    /// another name.
    pub(super) words: HashSet<&'p str>,
    variables: HashSet<Node>,
    edges: HashMap<Node, Vec<Node>>,
    /// The procedures and methods that a later definition replaces.
    pub(super) replaced: HashSet<Scope>,
    pub(super) replaced_names: HashSet<&'p str>,
    /// The first parameters of the handlers for unknown methods.
    undefined: Vec<Node>,
    /// What gets the call that made the frame of a method.
    own_calls: Vec<Node>,
    /// What gets the name of a method or a class from the language.
    told: Vec<Node>,
    /// The same, with the file and the statement that asks for it.
    pub(super) asked: Vec<(usize, usize, Node)>,
    /// The nodes whose value can reach a word that names or runs it.
    used: HashSet<Node>,
    /// The nodes that a listed name can reach.
    listed: HashSet<Node>,
    /// The nodes whose value can be compared with a listed name.
    compared: HashSet<Node>,
    /// The code whose variables a statement can write without their names.
    pub(super) open_scopes: HashSet<Scope>,
    /// Whether an object can get another class that has the name.
    pub(super) is_remade: bool,
    /// Whether an object can get the renamed member's class later.
    pub(super) is_own_again: bool,
    /// Whether some word is used as a name or run at all.
    uses: bool,
    /// The words that the frame of the renamed local variable runs or takes as
    /// names, or passes to something that does so in its caller.
    frame_uses: OnceCell<FrameUses>,
    /// The places from which no text comes into the frame.
    elsewhere: RefCell<HashSet<Step>>,
    calls: OnceCell<Calls<'p>>,
    /// The variables whose keys become variables of the renamed one's frame.
    filled_from: HashSet<Node>,
    /// The words where a name becomes the end of a path that is called.
    path_ends: OnceCell<PathEnds>,
    /// The words where a name becomes the subcommand of an ensemble that stands
    /// in a value.
    ensemble_ends: OnceCell<HashSet<Node>>,
}

/// The flow of a program, built when a step of the check first asks for it.
pub(super) struct LazyFlow<'p, 'a> {
    pub(super) program: &'p Program<'a>,
    flow: OnceCell<Flow<'p, 'a>>,
}

impl<'p, 'a> LazyFlow<'p, 'a> {
    pub(super) const fn of(program: &'p Program<'a>) -> Self {
        Self {
            program,
            flow: OnceCell::new(),
        }
    }

    pub(super) fn get(&self) -> &Flow<'p, 'a> {
        self.flow.get_or_init(|| Flow::of(self.program))
    }
}

impl<'p, 'a> Flow<'p, 'a> {
    fn of(program: &'p Program<'a>) -> Self {
        let mut flow = Self {
            program,
            procedures: HashMap::new(),
            methods: Vec::new(),
            writes: HashMap::new(),
            links: HashSet::new(),
            by_name: HashSet::new(),
            places: Vec::new(),
            bodies: Vec::new(),
            shared: HashSet::new(),
            linked: HashSet::new(),
            always_named: HashSet::new(),
            sites: Vec::new(),
            by_key: HashSet::new(),
            words: HashSet::new(),
            variables: HashSet::new(),
            edges: HashMap::new(),
            replaced: HashSet::new(),
            replaced_names: HashSet::new(),
            undefined: Vec::new(),
            own_calls: Vec::new(),
            told: Vec::new(),
            asked: Vec::new(),
            used: HashSet::new(),
            listed: HashSet::new(),
            compared: HashSet::new(),
            open_scopes: HashSet::new(),
            is_remade: false,
            is_own_again: false,
            uses: false,
            frame_uses: OnceCell::new(),
            elsewhere: RefCell::default(),
            calls: OnceCell::new(),
            filled_from: HashSet::new(),
            path_ends: OnceCell::new(),
            ensemble_ends: OnceCell::new(),
        };
        for file in 0..program.files.len() {
            flow.add_callables(file);
            flow.add_names(file);
        }
        flow.add_moved_procedures();
        for file in 0..program.files.len() {
            flow.add_file(file);
        }
        flow.add_unknown_names();
        flow.add_undefined_methods();
        flow.add_unseen_changes();
        flow.add_doubtful_calls();
        flow.find_uses();
        flow
    }

    /// The first argument of `method unknown {name args}` is the name of a
    /// method that the object doesn't have.
    fn add_undefined_methods(&mut self) {
        let handlers: HashSet<&str> = self
            .program
            .files
            .iter()
            .flat_map(|file| {
                let classes = file.document.analysis.all_classes.keys();
                classes.filter_map(|class| file.document.grammar(class))
            })
            .filter_map(|grammar| grammar.unknown_dispatch_method)
            .collect();
        let methods = self.methods.iter();
        let names = methods.filter(|method| handlers.contains(method.name));
        let names: Vec<Node> = names
            .filter_map(|method| self.parameters(method).next())
            .collect();
        self.told.extend(names.clone());
        self.undefined = names;
    }

    /// What gets the name of a method that an object doesn't have.
    pub(super) fn undefined_methods(&self) -> impl Iterator<Item = Node> {
        self.undefined.iter().cloned()
    }

    /// What gets a call of a method with its name: `info level 0`.
    pub(super) fn calls_of_methods(&self) -> impl Iterator<Item = Node> {
        self.own_calls.iter().cloned()
    }

    /// `$o $m`, where not every value of `o` has the class that is known.
    fn add_doubtful_calls(&mut self) {
        let mut found = Vec::new();
        for (index, file) in self.program.files.iter().enumerate() {
            let scan = Scan {
                program: self.program,
                file,
            };
            for (at, statement) in self.program.statements(file).enumerate() {
                let command = &statement.command;
                if scan.computed_call_elsewhere(statement)
                    && !self.is_certain(index, command.name(), command.span.start())
                {
                    found.push(Node::Word(index, at, 1));
                }
            }
        }
        for word in found {
            self.uses = true;
            self.add(word, Node::Used);
        }
    }

    fn add_callables(&mut self, index: usize) {
        let file = &self.program.files[index];
        let mut bodies = Vec::new();
        let earlier = &file.document.analysis.superseded_procs;
        let earlier = earlier
            .iter()
            .flat_map(|(name, found)| found.iter().map(move |procedure| (name, procedure, true)));
        let last = file.document.analysis.all_procs.iter();
        let last = last.map(|(name, procedure)| (name, procedure, false));
        for (name, procedure, is_replaced) in last.chain(earlier) {
            let name = tcl_syntax::naming::key_tail(name);
            let scope = (index, procedure.body_span.start());
            bodies.push(procedure.body_span);
            if is_replaced {
                self.replaced.insert(scope);
                self.replaced_names.insert(name);
            }
            self.procedures.entry(name).or_default().push(Callable {
                name,
                scope,
                parameters: procedure.params.iter().map(|p| p.name.clone()).collect(),
            });
        }
        for method in file.methods() {
            bodies.push(method.body_span);
            self.methods.push(Callable {
                name: &method.name,
                scope: (index, method.body_span.start()),
                parameters: method.params.iter().map(|p| p.name.clone()).collect(),
            });
        }
        for statement in &file.statements {
            let Some((name, parameters, body)) = written_method(statement) else {
                continue;
            };
            if bodies.iter().any(|known| known.start() == body.start()) {
                continue;
            }
            bodies.push(body);
            let scope = (index, body.start());
            self.replaced.insert(scope);
            self.replaced_names.insert(name);
            let rules =
                tcl_syntax::word_rules::WordValueRules::of_profile(Some(file.document.dialect));
            self.methods.push(Callable {
                name,
                scope,
                parameters: parse_param_list(parameters, rules)
                    .into_iter()
                    .map(|p| p.name)
                    .collect(),
            });
        }
        self.bodies.push(bodies);
    }

    /// A procedure also under the name that a `rename` gives it.
    fn add_moved_procedures(&mut self) {
        let program = self.program;
        let mut moves: Vec<(&str, &str)> = Vec::new();
        for file in &program.files {
            let registry = file.document.registry;
            moves.extend(program.statements(file).filter_map(|statement| {
                let args = statement.command.texts.get(1..)?;
                let (from, to) = moved_command(registry, statement.command.name(), args)?;
                let (from, to) = (key_tail(from), key_tail(to));
                (!to.is_empty() && from != to).then_some((from, to))
            }));
        }
        // Each round follows one more move of the same procedure.
        for _ in 0..moves.len() {
            let mut is_changed = false;
            for (from, to) in &moves {
                for procedure in self.procedures.get(from).cloned().unwrap_or_default() {
                    let known = self.procedures.entry(to).or_default();
                    if known.iter().all(|known| known.scope != procedure.scope) {
                        known.push(procedure);
                        is_changed = true;
                    }
                }
            }
            if !is_changed {
                break;
            }
        }
    }

    /// Which names other frames can use, and which words can be names.
    fn add_names(&mut self, index: usize) {
        let program = self.program;
        let file = &program.files[index];
        let scan = Scan { program, file };
        let registry = file.document.registry;
        for statement in program.statements(file) {
            let texts = &statement.command.texts;
            let declares = statement.definition.as_ref().is_some_and(|definition| {
                let member = definition.member;
                member.is_some_and(|member| member.all_args_var)
            });
            let head = statement.command.name();
            let args = texts.get(1..).unwrap_or_default();
            let links = declares || is_scope_alias_call(registry, head, args);
            let shifts = registry
                .get(head)
                .is_some_and(|spec| spec.traits.contains(Traits::EVALUATES_IN_SHIFTED_FRAME));
            let defines = registry
                .get(head)
                .is_some_and(|spec| spec.traits.contains(Traits::DEFINES_PROCEDURE));
            let traits = super::ordinary::traits_of(file, statement);
            let traces = traits.contains(Traits::TARGETS_VARIABLE_BY_NAME);
            let from_a_caller = traits.contains(Traits::ALIASES_CALLER_FRAME);
            let scope = self.scope_at(index, statement.command.span.start());
            for (word, text) in texts.iter().enumerate().skip(1) {
                if !defines && !scan.has_role(statement, word, &[ArgRole::Body]) {
                    let first = text.split_whitespace().next().unwrap_or_default();
                    self.words.insert(tcl_syntax::naming::key_tail(first));
                }
                // `$name` links another variable, which has a site of its own.
                let is_computed = |name: &&str| {
                    let last = name.rsplit("::").next().unwrap_or_default();
                    let last = last
                        .strip_prefix('$')
                        .map(|last| last.trim_matches(['{', '}']));
                    last.is_some_and(|last| last.chars().all(is_name_part))
                };
                let names = text.split_whitespace().filter(|name| !is_computed(name));
                let names = names.map(plain_name);
                if links {
                    let linked = names.clone().map(|name| (index, scope, name));
                    self.links.extend(linked);
                    let by_name = variables_in(text).into_iter();
                    let by_name = by_name.map(|name| (index, scope, plain_name(&name)));
                    self.by_name.extend(by_name);
                }
                if links && (declares || from_a_caller) {
                    self.shared.extend(names);
                } else if links {
                    let names = names.flat_map(|name| [(TOP, name.clone()), (scope, name)]);
                    self.linked.extend(names);
                }
                if shifts {
                    let is_code = statement.command.argv[word].kind == TokenType::Str;
                    let parts = text
                        .split(|c: char| !is_name_part(c) && c != '$' && c != '\\')
                        .filter(|part| is_code || !part.starts_with('$'));
                    let names = parts.flat_map(|part| part.split(['$', '\\']));
                    self.shared.extend(names.map(plain_name));
                }
                for name in variables_in(text) {
                    if name.contains("::") {
                        self.shared.insert(plain_name(&name));
                    }
                }
                if scan.has_role(statement, word, &WRITTEN) {
                    let qualified = text.split_whitespace().filter(|name| name.contains("::"));
                    self.shared.extend(qualified.map(plain_name));
                } else if (statement.definition.is_some() && !declares || traces)
                    && !scan.has_role(statement, word, &DEFINING)
                {
                    self.always_named.extend(names_in(text, TokenType::Str));
                }
            }
        }
    }

    fn add_unknown_names(&mut self) {
        let callables = self.procedures.values().flatten().chain(&self.methods);
        let results: Vec<Scope> = callables.map(|callable| callable.scope).collect();
        for scope in results.into_iter().chain([TOP]) {
            self.add(Node::Returned(scope), Node::SomeReturned);
        }
        let mut open = Vec::new();
        for method in &self.methods {
            open.extend(self.parameters(method).map(|to| (Node::SomeParameter, to)));
        }
        for (from, to) in open {
            self.add(from, to);
        }
        self.follow_names();
    }

    /// The names of all variables and procedures.
    fn named(&self) -> impl Iterator<Item = &str> {
        let variables = self.variables.iter().filter_map(|node| match node {
            Node::Variable(_, name) => Some(name.as_str()),
            _ => None,
        });
        variables.chain(self.procedures.keys().copied())
    }

    /// Joins each computed name with the variables or procedures whose names
    /// can reach it.
    fn follow_names(&mut self) {
        let sites = std::mem::take(&mut self.sites);
        let procedures = self.procedures.values().flatten();
        let parameters: Vec<Node> = procedures
            .flat_map(|known| self.parameters(known))
            .collect();
        for parameter in parameters {
            self.add(Node::ToEachParameter, parameter);
        }
        for variable in Vec::from_iter(self.variables.iter().cloned()) {
            let Node::Variable(scope, _) = &variable else {
                continue;
            };
            for group in Group::EVERY.into_iter().filter(|group| group.has(*scope)) {
                self.add(Node::ToEach(group), variable.clone());
                self.add(variable.clone(), Node::FromEach(group));
            }
        }
        for (from, to) in self.links_of_names(&sites) {
            self.add(from, to);
        }
    }

    /// A new way for a value can bring more names, so this goes on until none
    /// comes.
    fn links_of_names(&self, sites: &[Site]) -> Vec<(Node, Node)> {
        let mut all = Sources::of(self, sites);
        let variables: Vec<_> = (self.variables.iter())
            .filter_map(|node| match node {
                Node::Variable(scope, name) => {
                    Some((all.numbers[node], *scope, all.known[name.as_str()]))
                }
                _ => None,
            })
            .collect();
        let parameters: Vec<(usize, Vec<usize>)> = (self.procedures.iter())
            .map(|(name, procedures)| {
                let nodes = procedures.iter().flat_map(|known| self.parameters(known));
                let nodes = nodes.map(|node| all.numbers[&node]);
                (all.known[*name], nodes.collect())
            })
            .collect();
        // A pair of nodes by number: there can be a million of them.
        let mut known: HashSet<(usize, usize)> = HashSet::new();
        loop {
            let before = all.new.len();
            for site in sites {
                if known.len() > MOST_PAIRS {
                    self.program.is_too_large.set(true);
                }
                if !self.program.goes_on() {
                    return Vec::new();
                }
                let own = all.numbers[&site.node];
                let names = match &site.last_part {
                    Some(name) => all.only(name),
                    None => all.names_reaching(&site.name),
                };
                let is_any = matches!(names, Names::All);
                if matches!(site.node, Node::Called(..)) {
                    let every = all.numbers.get(&Node::ToEachParameter).copied();
                    let nodes: Vec<usize> = if is_any {
                        every.into_iter().collect()
                    } else {
                        (parameters.iter())
                            .filter(|(name, _)| names.has(*name))
                            .flat_map(|(_, nodes)| nodes.iter().copied())
                            .collect()
                    };
                    for node in nodes.into_iter().filter(|node| known.insert((own, *node))) {
                        all.join(site, node, (false, true));
                    }
                    continue;
                }
                let writes = !matches!(site.node, Node::Read(..));
                let group = is_any.then(|| site.reach.group());
                if let Some(group) = group
                    && let Some(from) = all.numbers.get(&Node::FromEach(group)).copied()
                    && known.insert((own, from))
                {
                    all.join(site, from, (true, false));
                    all.join(site, all.numbers[&Node::ToEach(group)], (false, writes));
                }
                let nodes = (variables.iter())
                    .filter(|(_, scope, name)| site.reach.has(*scope) && names.has(*name))
                    .filter(|(_, scope, _)| !group.is_some_and(|group| group.has(*scope)))
                    .filter(|(number, ..)| known.insert((own, *number)));
                for (number, ..) in nodes {
                    all.join(site, *number, (true, writes));
                }
            }
            if all.new.len() == before {
                let node = |number: usize| all.nodes[number].clone();
                return (all.new.iter())
                    .map(|(from, to)| (node(*from), node(*to)))
                    .collect();
            }
        }
    }

    fn parameters(&self, callable: &Callable<'p>) -> impl Iterator<Item = Node> {
        let scope = callable.scope;
        callable
            .parameters
            .iter()
            .map(move |name| self.variable(scope, name))
    }

    pub(super) fn scope_at(&self, file: usize, offset: u32) -> Scope {
        self.bodies[file]
            .iter()
            .filter(|body| contains(**body, offset))
            .min_by_key(|body| body.end() - body.start())
            .map_or(TOP, |body| (file, body.start()))
    }

    pub(super) fn variable(&self, scope: Scope, name: &str) -> Node {
        let plain = plain_name(name);
        let is_shared = name.contains("::")
            || self.shared.contains(name)
            || self.linked.contains(&(scope, plain.clone()));
        Node::Variable((!is_shared).then_some(scope), plain)
    }

    fn add(&mut self, from: Node, to: Node) {
        if from != to {
            for node in [&from, &to] {
                if matches!(node, Node::Variable(..)) && !self.variables.contains(node) {
                    self.variables.insert(node.clone());
                }
            }
            self.edges.entry(from).or_default().push(to);
        }
    }

    /// Whether the text at `offset` can reach a word that is used as a name or
    /// run.
    pub(super) fn reaches_use(&self, file: usize, offset: u32) -> bool {
        if !self.uses {
            return false;
        }
        let Some((statement, word)) = self.program.files[file].statement_at(offset) else {
            return true;
        };
        let known = self.program.files[file]
            .statements
            .iter()
            .position(|known| std::ptr::eq(known, statement));
        let Some(index) = known.filter(|_| statement.definition.is_none()) else {
            return true;
        };
        self.is_outside_call(file, statement) && self.may_be_a_call(statement, word)
            || self.used.contains(&Node::Word(file, index, word))
    }

    /// Whether the name at `offset` can become the end of a path that the
    /// program calls.
    pub(super) fn reaches_a_path(&self, file: usize, offset: u32) -> bool {
        let ends = self.path_ends.get_or_init(|| self.find_path_ends());
        if ends.is_anything {
            return true;
        }
        if ends.words.is_empty() {
            return false;
        }
        let known = &self.program.files[file];
        let Some((statement, word)) = known.statement_at(offset) else {
            return true;
        };
        let mut all = known.statements.iter();
        let Some(index) = all.position(|known| std::ptr::eq(known, statement)) else {
            return true;
        };
        !self
            .reached([Node::Word(file, index, word)])
            .is_disjoint(&ends.words)
    }

    fn find_path_ends(&self) -> PathEnds {
        let (mut ends, mut fronts) = (HashSet::new(), Vec::new());
        let mut is_anything = false;
        for (file, known) in self.program.files.iter().enumerate() {
            let scan = Scan {
                program: self.program,
                file: known,
            };
            for (index, statement) in self.program.statements(known).enumerate() {
                let words = 0..statement.command.argv.len();
                for word in words.clone() {
                    match scan.path_end(statement, word) {
                        Some(PathEnd::Value) => {
                            ends.insert(Node::Word(file, index, word));
                        }
                        Some(PathEnd::Open) => {
                            ends.extend(words.clone().map(|word| Node::Word(file, index, word)));
                            fronts.push(Node::Word(file, index, word));
                        }
                        Some(PathEnd::Later) => is_anything = true,
                        None => {}
                    }
                }
            }
        }
        ends.extend(self.reached(fronts));
        ends.retain(|node| self.used.contains(node));
        ends.extend(self.ends_of_ensembles().iter().cloned());
        PathEnds {
            words: ends,
            is_anything,
        }
    }

    pub(super) fn ends_of_ensembles(&self) -> &HashSet<Node> {
        self.ensemble_ends
            .get_or_init(|| self.find_ends_of_ensembles())
    }

    /// The words behind a value that can be an ensemble of the procedure:
    /// `$o $m`, `eval $o sum`, `lappend call sum`. Also `ens $m`.
    fn find_ends_of_ensembles(&self) -> HashSet<Node> {
        let mut ends = HashSet::new();
        let Kind::Procedure(command) = &self.program.target.kind else {
            return ends;
        };
        let ensembles = super::callers::ensembles_of(self.program, command);
        if ensembles.is_empty() {
            return ends;
        }
        let named = self.reached_by_a_name(&ensembles);
        for (file, known) in self.program.files.iter().enumerate() {
            for (index, statement) in self.program.statements(known).enumerate() {
                let command = &statement.command;
                if statement.definition.is_some() {
                    continue;
                }
                let words = command.argv.len();
                let node = |word| Node::Word(file, index, word);
                let mut add = |word| {
                    if self.used.contains(&node(word)) {
                        ends.insert(node(word));
                    }
                };
                let spec = known.document.registry.get(command.name());
                let scope = self.scope_at(file, command.span.start());
                if words > 2
                    && spec.is_some_and(|spec| {
                        spec.lowering_hook == Some(LoweringHookId::AppendOrLappend)
                    })
                    && named.contains(&self.variable(scope, &bare_name(&command.texts[1])))
                {
                    (2..words).for_each(&mut add);
                }
                let is_dynamic = |word: usize| {
                    command.argv[word].kind != TokenType::Str
                        && tcl_compiler::naming::is_dynamic_word(&command.texts[word])
                };
                let is_value = |word: &usize| {
                    let name = tcl_syntax::naming::key_tail(&command.texts[*word]);
                    is_dynamic(*word) && named.contains(&node(*word))
                        // `ens $m`
                        || ensembles.contains(name) && *word + 1 < words && is_dynamic(*word + 1)
                };
                for word in (0..words).filter(is_value) {
                    if command.texts[word].contains(char::is_whitespace) {
                        add(word);
                    }
                    if word + 1 < words {
                        add(word + 1);
                    }
                }
                let scan = Scan {
                    program: self.program,
                    file: known,
                };
                // What runs with the value in front needs no value itself.
                let heads = (0..words - 1).filter(is_value);
                let heads = heads.filter(|word| *word == 0 || scan.runs(statement, *word));
                ends.extend(heads.map(|word| node(word + 1)));
            }
        }
        ends
    }

    /// All that the name of one of `ensembles` reaches.
    fn reached_by_a_name(&self, ensembles: &HashSet<&str>) -> HashSet<Node> {
        let is_name = |text: &str| {
            let is_part = |c: char| is_name_part(c) || c == ':' || c.is_whitespace();
            text.chars().all(is_part)
                && text
                    .split_whitespace()
                    .any(|name| ensembles.contains(tcl_syntax::naming::key_tail(name)))
        };
        let mut start = Vec::new();
        for (file, known) in self.program.files.iter().enumerate() {
            for (index, statement) in self.program.statements(known).enumerate() {
                let words = 1..statement.command.texts.len();
                let words = words.filter(|word| is_name(&statement.command.texts[*word]));
                start.extend(words.map(|word| Node::Word(file, index, word)));
            }
        }
        self.reached(start)
    }

    /// Whether the text at `offset` can reach the frame of the renamed local
    /// variable and be a name or a script there.
    pub(super) fn reaches_the_frame(&self, file: usize, offset: u32) -> bool {
        let known = &self.program.files[file];
        let Some((statement, word)) = known.statement_at(offset) else {
            return true;
        };
        let mut all = known.statements.iter();
        let Some(index) = all.position(|known| std::ptr::eq(known, statement)) else {
            return true;
        };
        let uses = self.frame_uses.get_or_init(|| self.find_frame_uses());
        let start = Step {
            node: Node::Word(file, index, word),
            from: None,
            is_foreign: false,
        };
        let mut elsewhere = self.elsewhere.borrow_mut();
        let mut open = vec![start.clone()];
        let mut seen = HashSet::from([start]);
        while let Some(step) = open.pop() {
            if elsewhere.contains(&step) {
                continue;
            }
            if uses.own.contains(&step.node) || !step.is_foreign && uses.near.contains(&step.node) {
                return true;
            }
            let passage = self.passage(step.from.as_ref(), &step.node);
            for next in self.after(&step.node) {
                if let Some(next) = self.step(&step, next, &passage)
                    && seen.insert(next.clone())
                {
                    open.push(next);
                }
            }
        }
        elsewhere.extend(seen);
        false
    }

    /// The nodes after this one, with those of a group in the group's place.
    fn after(&self, node: &Node) -> impl Iterator<Item = &Node> {
        let after = |node: &Node| self.edges.get(node).into_iter().flatten();
        after(node).flat_map(move |next| {
            let is_group = matches!(
                next,
                Node::FromEach(_) | Node::ToEach(_) | Node::ToEachParameter
            );
            let group = is_group.then(|| after(next)).into_iter().flatten();
            group.chain((!is_group).then_some(next))
        })
    }

    fn step(&self, step: &Step, next: &Node, passage: &Passage) -> Option<Step> {
        let from = match (&step.node, next) {
            (Node::Written(..), Node::Variable(..)) => {
                if !self.passes(passage, next) {
                    return None;
                }
                Some(step.node.clone())
            }
            // An alias keeps nothing: what it gives came from there.
            (Node::Variable(..), Node::Written(..)) if step.from.as_ref() == Some(next) => {
                return None;
            }
            (Node::Variable(..), Node::Written(..)) => Some(step.node.clone()),
            _ => None,
        };
        let is_foreign = match (&step.node, next) {
            (Node::Word(file, index, word), Node::Variable(Some(scope), _)) => {
                let known = &self.program.files[*file];
                let statement = &known.statements[*index];
                let offset = statement.command.span.start();
                if self.scope_at(*file, offset) == *scope {
                    step.is_foreign
                } else {
                    let scan = Scan {
                        program: self.program,
                        file: known,
                    };
                    !scan.has_role(statement, *word, &[ArgRole::ParamList])
                        && scan.used_frame(statement) == UsedFrame::Other
                        && !scan.in_unknown_frame(offset)
                }
            }
            (Node::Variable(own, _), Node::Variable(scope, _)) => step.is_foreign && own == scope,
            (_, Node::Word(..) | Node::Body(..)) => step.is_foreign,
            _ => false,
        };
        Some(Step {
            node: next.clone(),
            from,
            is_foreign,
        })
    }

    /// To which variables a statement that computes a variable's name can give
    /// the value of `from`.
    fn passage(&self, from: Option<&Node>, site: &Node) -> Passage {
        let (Some(from @ Node::Variable(..)), Node::Written(file, index)) = (from, site) else {
            return Passage::All;
        };
        let scan = Scan {
            program: self.program,
            file: &self.program.files[*file],
        };
        let statement = &scan.file.statements[*index];
        if !super::ordinary::traits_of(scan.file, statement).contains(Traits::ALIASES_CALLER_FRAME)
        {
            let words = 1..statement.command.argv.len();
            let written = words.filter(|word| scan.has_role(statement, *word, &WRITTEN));
            return if written.count() != 1 || self.by_key.contains(site) {
                Passage::All
            } else {
                Passage::None
            };
        }
        let texts = &statement.command.texts;
        let locals: Vec<&str> = Scan::local_names(statement)
            .map(|word| texts[word].as_str())
            .collect();
        let alias = Alias {
            own: self.scope_at(*file, statement.command.span.start()),
            is_next: matches!(super::ordinary::level(statement), None | Some("1")),
            locals: (!locals
                .iter()
                .any(|name| tcl_compiler::naming::is_dynamic_word(name)))
            .then(|| locals.into_iter().map(plain_name).collect()),
        };
        Passage::Alias {
            from_a_local: alias.is_local(from),
            from_a_caller: self.is_of_a_caller(&alias, from),
            alias,
        }
    }

    fn passes(&self, passage: &Passage, to: &Node) -> bool {
        match passage {
            Passage::All => true,
            Passage::None => false,
            // From a variable of the caller to its local names, not to another
            // variable of a caller.
            Passage::Alias {
                alias,
                from_a_local,
                from_a_caller,
            } => {
                (*from_a_local || *from_a_caller) && alias.is_local(to)
                    || *from_a_local && self.is_of_a_caller(alias, to)
            }
        }
    }

    fn is_of_a_caller(&self, alias: &Alias, node: &Node) -> bool {
        matches!(node, Node::Variable(scope, _)
            if scope.is_none_or(|scope| !alias.is_next || self.may_call(scope, alias.own)))
    }

    fn find_frame_uses(&self) -> FrameUses {
        let mut uses = FrameUses {
            own: self.filled_from.clone(),
            near: HashSet::new(),
        };
        let (mut near, mut own) = (Vec::new(), HashSet::new());
        for (index, file) in self.program.files.iter().enumerate() {
            let scan = Scan {
                program: self.program,
                file,
            };
            for (at, statement) in self.program.statements(file).enumerate() {
                let words = scan.computed_uses(statement).into_iter();
                let node = |word| Node::Word(index, at, word);
                let frame = scan.used_frame(statement);
                if frame == UsedFrame::Other {
                    continue;
                }
                let scope = self.scope_at(index, statement.command.span.start());
                let is_own = scan.can_see_the_cell(statement);
                if is_own {
                    own.insert(scope);
                }
                let is_next = matches!(super::ordinary::level(statement), None | Some("1"));
                if frame == UsedFrame::Own || !is_next {
                    uses.own.extend(words.map(node));
                    continue;
                }
                near.extend(words.clone().map(|word| (scope, node(word))));
                if is_own && !scan.shifts_the_frame(statement) {
                    let names: Vec<usize> = Scan::local_names(statement).collect();
                    let local = words.filter(|word| names.contains(word));
                    uses.own.extend(local.map(node));
                }
            }
        }
        let near = near.into_iter().filter(|(called, _)| {
            let mut callers = own.iter();
            callers.any(|caller| self.may_call(*caller, *called))
        });
        uses.near = near.map(|(_, word)| word).collect();
        uses
    }

    /// Whether the procedure with the body `procedure` can run in the frame of the
    /// one with the body `caller`.
    fn may_call(&self, caller: Scope, procedure: Scope) -> bool {
        let calls = self.calls.get_or_init(|| self.find_calls());
        let Some(name) = calls.names.get(&procedure) else {
            return true;
        };
        let runs_a_value = calls.runs_anywhere || calls.runs.contains(&caller);
        calls.anywhere.contains(name)
            || calls
                .said
                .get(&caller)
                .is_some_and(|said| said.contains(name))
            || runs_a_value && calls.as_text.contains(name)
    }

    fn find_calls(&self) -> Calls<'p> {
        let mut calls = Calls::default();
        for (name, all) in &self.procedures {
            calls
                .names
                .extend(all.iter().map(|known| (known.scope, *name)));
        }
        let program: &'p Program<'_> = self.program;
        for (index, file) in program.files.iter().enumerate() {
            let scan = Scan { program, file };
            for statement in program.statements(file) {
                let command = &statement.command;
                let has = |word: usize, role: ArgRole| scan.has_role(statement, word, &[role]);
                if (1..command.argv.len()).any(|word| has(word, ArgRole::ParamList)) {
                    continue;
                }
                let parts = |word: usize| {
                    let parts = command.texts[word].split(|c: char| !is_name_part(c));
                    parts.map(tcl_syntax::naming::key_tail)
                };
                let runs = scan.has_a_computed_head(statement)
                    || (1..command.argv.len()).any(|word| {
                        command.argv[word].kind != TokenType::Str
                            && scan.runs(statement, word)
                            && tcl_compiler::naming::is_dynamic_word(&command.texts[word])
                    });
                // The statements of a body are looked at on their own.
                let is_body = |word: usize| {
                    command.argv[word].kind == TokenType::Str && has(word, ArgRole::Body)
                };
                let words = (1..command.argv.len()).filter(|word| !is_body(*word));
                let texts: Vec<&str> = words.flat_map(parts).collect();
                let offset = command.span.start();
                if scan.in_unknown_frame(offset) || scan.shifts_the_frame(statement) {
                    calls.anywhere.extend(parts(0).chain(texts.iter().copied()));
                    calls.runs_anywhere |= runs;
                }
                let scope = self.scope_at(index, offset);
                let said = calls.said.entry(scope).or_default();
                said.extend(parts(0).chain(texts.iter().copied()));
                calls.as_text.extend(texts);
                if runs {
                    calls.runs.insert(scope);
                }
            }
        }
        calls
    }

    /// Whether the program compares the word at `offset` with the names that a
    /// command gives.
    pub(super) fn is_compared_with_names(&self, file: usize, offset: u32) -> bool {
        let known = self.program.files[file]
            .statement_at(offset)
            .and_then(|(statement, word)| {
                let mut all = self.program.files[file].statements.iter();
                let index = all.position(|known| std::ptr::eq(known, statement))?;
                Some((index, word))
            });
        known.is_some_and(|(index, word)| {
            self.listed.contains(&Node::Compared(file, index))
                || self.compared.contains(&Node::Word(file, index, word))
        })
    }

    fn find_uses(&mut self) {
        let mut backwards: HashMap<&Node, Vec<&Node>> = HashMap::new();
        let mut forwards: HashMap<&Node, Vec<&Node>> = HashMap::new();
        for (from, all) in &self.edges {
            for to in all {
                backwards.entry(to).or_default().push(from);
                forwards.entry(from).or_default().push(to);
            }
        }
        self.used = reached(&backwards, &[&Node::Used]);
        let listed = reached(&forwards, &[&Node::Listed]);
        let comparisons: Vec<&Node> = listed
            .iter()
            .filter(|node| matches!(node, Node::Compared(..)))
            .collect();
        self.compared = reached(&backwards, &comparisons);
        self.listed = listed;
    }

    pub(super) fn reached(&self, start: impl IntoIterator<Item = Node>) -> HashSet<Node> {
        let mut open: Vec<Node> = start.into_iter().collect();
        let mut seen: HashSet<Node> = open.iter().cloned().collect();
        while let Some(node) = open.pop() {
            for next in self.edges.get(&node).into_iter().flatten() {
                if seen.insert(next.clone()) {
                    open.push(next.clone());
                }
            }
        }
        seen
    }

    /// Whether the text at `offset` can be compared with a name that the
    /// language tells the program, such as the running method's.
    pub(super) fn is_compared(&self, file: usize, offset: u32) -> bool {
        let is_told = matches!(self.program.target.kind, Kind::Class(_) | Kind::Method(_));
        if !is_told || self.told.is_empty() {
            return false;
        }
        let known = &self.program.files[file];
        let Some((statement, word)) = known.statement_at(offset) else {
            return false;
        };
        let Some(index) = known
            .statements
            .iter()
            .position(|known| std::ptr::eq(known, statement))
        else {
            return false;
        };
        let told = self.reached(self.told.iter().cloned());
        let texts = self.reached([Node::Word(file, index, word)]);
        texts.iter().any(|node| {
            let Node::Word(file, index, word) = *node else {
                return false;
            };
            let scan = Scan {
                program: self.program,
                file: &self.program.files[file],
            };
            let statement = &scan.file.statements[index];
            let meets = |other: usize| told.contains(&Node::Word(file, index, other));
            if scan.has_role(statement, word, &[ArgRole::Expr]) {
                return meets(word) || told.contains(&Node::Compared(file, index));
            }
            let words = 1..statement.command.argv.len();
            scan.tells_no_name(statement) && words.filter(|other| *other != word).any(meets)
        })
    }

    /// Whether no code of the program says what the command does.
    fn is_outside_call(&self, file: usize, statement: &Statement) -> bool {
        let document = self.program.files[file].document;
        let head = statement.command.name();
        (statement.is_a_guess || document.registry.get(head).is_none())
            && !self
                .procedures
                .contains_key(tcl_syntax::naming::key_tail(head))
            && !is_object_word(statement.command.argv[0].kind)
            && document
                .receiver(head, statement.command.span.start())
                .is_none()
    }

    /// Whether the word is the old name, or the old name behind an object.
    fn may_be_a_call(&self, statement: &Statement, word: usize) -> bool {
        let name = self.program.target.name.as_str();
        let text = statement.command.texts.get(word).map_or("", String::as_str);
        let mut words = text.split_whitespace();
        let first = words.next().unwrap_or_default();
        first == name
            || words.next() == Some(name)
                && (first.starts_with(['$', '['])
                    || crate::definition::is_self_dispatch_keyword(first))
    }

    fn add_file(&mut self, file: usize) {
        let program = self.program;
        let statements = &program.files[file].statements;
        let scan = Scan {
            program,
            file: &program.files[file],
        };
        let places = nested(statements);
        let mut last: HashMap<(usize, usize), usize> = HashMap::new();
        for (index, outer) in &places {
            if let Some(outer) = outer {
                last.insert(*outer, *index);
            }
        }
        let nesting: HashMap<usize, (usize, usize)> = places
            .iter()
            .filter_map(|(index, outer)| Some((*index, (*outer)?)))
            .collect();
        self.places.push(nesting.clone());
        let mut results: HashMap<usize, Node> = HashMap::new();
        for (index, outer) in places.into_iter().take_while(|_| program.goes_on()) {
            // The argument of `eval [list $o m]` is a statement of its own.
            if let Some((outer, word)) = outer
                && contains(
                    statements[index].command.argv[0].span,
                    statements[outer].command.argv[word].span.start(),
                )
            {
                self.add(Node::Word(file, index, 0), Node::Word(file, outer, word));
            }
            let result = outer.map_or(Node::Nowhere, |(outer, word)| {
                let around = results.get(&outer).unwrap_or(&Node::Nowhere);
                match result_in(&scan, &statements[outer], word) {
                    ResultOf::Word => Node::Word(file, outer, word),
                    ResultOf::Command => {
                        let compared = Node::Compared(file, outer);
                        let is_condition = runs_a_body(&scan, &statements[outer]);
                        if !is_condition && !gives_a_number(Scan::word(&statements[outer], word)) {
                            self.add(compared.clone(), around.clone());
                        }
                        compared
                    }
                    ResultOf::Script if scan.leaves_script(&statements[index]) => {
                        self.add_return(file, index, &nesting);
                        Node::Left(file, index)
                    }
                    ResultOf::Script if last[&(outer, word)] != index => Node::Nowhere,
                    ResultOf::Script => {
                        let scope = self.scope_at(file, statements[index].command.span.start());
                        let body = statements[outer].command.argv[word].span;
                        if scope != TOP && body.start() <= scope.1 && scope.1 <= body.end() {
                            Node::Returned(scope)
                        } else {
                            Node::Body(file, outer)
                        }
                    }
                    ResultOf::Unknown => Node::Script,
                }
            });
            let tells = scan.tells_a_name(&statements[index]);
            if tells || lists_the_name(&scan, &statements[index]) {
                let in_word = outer.map(|(outer, word)| Node::Word(file, outer, word));
                for node in std::iter::once(result.clone()).chain(in_word) {
                    if tells {
                        self.told.push(node.clone());
                    }
                    self.asked.push((file, index, node));
                }
            }
            if statements[index].definition.is_none() {
                self.add_statement(&scan, (file, index), &result);
            }
            results.insert(index, result);
        }
        for (index, statement) in program.statements(scan.file).enumerate() {
            for word in scan.computed_uses(statement) {
                self.uses = true;
                self.add(Node::Word(file, index, word), Node::Used);
            }
            self.add_reads(&scan, (file, index));
        }
    }

    /// A `return` ends the procedure, or a `catch` around it.
    fn add_return(&mut self, file: usize, index: usize, around: &HashMap<usize, (usize, usize)>) {
        let at = self.program.files[file].statements[index].command.span;
        let scope = self.scope_at(file, at.start());
        self.add(Node::Left(file, index), Node::Returned(scope));
        let mut inner = index;
        while let Some((outer, _)) = around.get(&inner) {
            self.add(Node::Left(file, index), Node::Body(file, *outer));
            inner = *outer;
        }
    }

    /// `$v` in a word gives the word the value of `v`.
    fn add_reads(&mut self, scan: &Scan<'_, '_>, (file, index): (usize, usize)) {
        let statement = &scan.file.statements[index];
        let command = &statement.command;
        let scope = self.scope_at(file, command.span.start());
        for (word, (token, text)) in command.argv.iter().zip(&command.texts).enumerate() {
            let is_value = scan.has_role(statement, word, &[ArgRole::Expr]);
            if is_value {
                for name in variables_in(text) {
                    self.add(self.variable(scope, &name), Node::Compared(file, index));
                }
            }
            if token.kind == TokenType::Str && !is_value {
                continue;
            }
            for name in variables_in(text) {
                self.add(self.variable(scope, &name), Node::Word(file, index, word));
            }
        }
    }

    fn add_statement(&mut self, scan: &Scan<'p, '_>, (file, index): (usize, usize), result: &Node) {
        let statement = &scan.file.statements[index];
        let command = &statement.command;
        let head = command.name();
        let words: Vec<Node> = (1..command.argv.len())
            .map(|word| Node::Word(file, index, word))
            .collect();
        if let Some(procedures) = self.procedures.get(tcl_syntax::naming::key_tail(head)) {
            let parameters: Vec<Node> = procedures
                .iter()
                .flat_map(|procedure| self.parameters(procedure))
                .collect();
            let results: Vec<Scope> = procedures.iter().map(|known| known.scope).collect();
            self.add_all(&words, &parameters);
            self.add_writes_by_name((file, index), statement);
            for scope in results {
                self.add(Node::Returned(scope), result.clone());
            }
            return;
        }
        let registry = scan.file.document.registry;
        // `puts` gives nothing back.
        if registry.only_shows_text(head) {
            return;
        }
        let Some(spec) = registry.get(head) else {
            self.add_all(&words, std::slice::from_ref(result));
            if tcl_compiler::naming::is_dynamic_word(head) {
                let called = Node::Called(file, index);
                self.add_all(&words, std::slice::from_ref(&called));
                let word = Node::Word(file, index, 0);
                self.add_site(called, word, head, Reach::Shared);
            }
            self.add_method_call(statement, &words, result);
            return;
        };
        if statement.is_a_guess {
            self.add_all(&words, std::slice::from_ref(result));
        }
        if spec.definition_body.is_some() || scan.is_self(statement) {
            self.add_method_call(statement, &words, result);
        }
        if spec.traits.contains(Traits::TCLOO_NEXT_CHAIN) {
            self.add_all(&words, &[Node::SomeParameter]);
            self.add(Node::SomeReturned, result.clone());
        }
        self.add_command(scan, (file, index), result);
    }

    /// `text` is the computed name as the program writes it. A name with a
    /// computed part and a fixed one, such as `T$n`, is built at run time, and
    /// no text holds it.
    fn add_site(&mut self, node: Node, name: Node, text: &str, reach: Reach) {
        let (path, last) = text.rsplit_once("::").unwrap_or(("", text));
        let is_computed = tcl_compiler::naming::is_dynamic_word(last);
        let is_one_value = last.starts_with('[') && last.ends_with(']')
            || last.strip_prefix('$').is_some_and(|name| {
                let name = name.strip_prefix('{').unwrap_or(name);
                let name = name.strip_suffix('}').unwrap_or(name);
                name.chars().all(is_name_part) || name.contains('(') && name.ends_with(')')
            });
        // Brackets can hold a `::` themselves.
        let is_code = text.contains('[');
        if is_computed && !is_one_value && !is_code {
            return;
        }
        let is_path = !path.is_empty() && !is_code || text.starts_with("::");
        self.sites.push(Site {
            node,
            name,
            last_part: (!is_computed && !is_code).then(|| last.to_owned()),
            reach: if is_path { Reach::Shared } else { reach },
        });
    }

    /// The variables that a command writes, and the sites of the names that it
    /// computes.
    fn written_by(&mut self, scan: &Scan<'_, '_>, (file, index): (usize, usize)) -> Vec<Node> {
        let statement = &scan.file.statements[index];
        let command = &statement.command;
        let registry = scan.file.document.registry;
        let scope = self.scope_at(file, command.span.start());
        let has = |word: usize, roles: &[ArgRole]| scan.has_role(statement, word, roles);
        let args: Vec<&str> = command.texts.iter().skip(1).map(String::as_str).collect();
        // `on error {message options}` of a `try`.
        let bound: Vec<usize> = registry
            .clause_plan(command.name(), &args)
            .iter()
            .flat_map(|plan| &plan.clauses)
            .flat_map(|clause| clause.operands(ArgRole::LoopVarList))
            .map(|argument| argument + 1)
            .collect();
        let links = is_scope_alias_call(registry, command.name(), &command.texts[1..]);
        let hook = registry
            .get(command.name())
            .and_then(|spec| spec.lowering_hook);
        let mut written = Vec::new();
        let aliases =
            super::ordinary::traits_of(scan.file, statement).contains(Traits::ALIASES_CALLER_FRAME);
        let reach = || match super::ordinary::level(statement).filter(|_| aliases) {
            Some("#0") => Reach::Shared,
            Some("0") => Reach::Of(scope),
            _ if aliases || scan.in_unknown_frame(command.span.start()) => Reach::Callers,
            _ => Reach::Of(scope),
        };
        for (word, text) in command.texts.iter().enumerate().skip(1) {
            if !has(word, &WRITTEN) && !bound.contains(&word) {
                continue;
            }
            let value = match hook {
                Some(LoweringHookId::Set) => Some(2),
                Some(LoweringHookId::Variable) => Some(word + 1),
                _ => None,
            }
            .filter(|value| *value < command.texts.len());
            if !links || value.is_some() {
                for name in text.split_whitespace() {
                    self.add_write((file, index), name, value);
                }
            }
            let names = array_name(text);
            for name in names.split_whitespace() {
                written.push(if tcl_compiler::naming::is_dynamic_word(name) {
                    let site = Node::Written(file, index);
                    self.add_site(site.clone(), Node::Word(file, index, word), name, reach());
                    site
                } else {
                    self.variable(scope, &bare_name(name))
                });
            }
        }
        let makes_variables = registry
            .get(command.name())
            .and_then(|spec| spec.resolve_subcommand(command.texts.get(1)?))
            .is_some_and(|sub| sub.analyser_hook == Some(AnalyserHookId::DictWith));
        if makes_variables {
            let site = Node::Written(file, index);
            for name in written.clone() {
                if scan.can_see_the_cell(statement) {
                    self.uses = true;
                    self.add(name.clone(), Node::Used);
                    self.filled_from.insert(name.clone());
                }
                self.add(name.clone(), site.clone());
                self.by_key.insert(site.clone());
                self.add_site(site.clone(), name, "$key", reach());
            }
            written.push(site);
        }
        for (word, text) in command.texts.iter().enumerate().skip(1) {
            let name = array_name(text);
            if has(word, &[ArgRole::VarRead]) && tcl_compiler::naming::is_dynamic_word(name) {
                let site = Node::Read(file, index);
                self.add_site(site.clone(), Node::Word(file, index, word), name, reach());
                written.push(site);
            }
        }
        written
    }

    /// A command that the registry describes.
    fn add_command(&mut self, scan: &Scan<'_, '_>, (file, index): (usize, usize), result: &Node) {
        let statement = &scan.file.statements[index];
        let command = &statement.command;
        let registry = scan.file.document.registry;
        let args: Vec<&str> = command.texts.iter().skip(1).map(String::as_str).collect();
        let scope = self.scope_at(file, command.span.start());
        let runs_a_body = runs_a_body(scan, statement);
        let has = |word: usize, roles: &[ArgRole]| scan.has_role(statement, word, roles);
        let traits = super::ordinary::traits_of(scan.file, statement);
        let written = self.written_by(scan, (file, index));
        if sets_an_unknown_handler(registry, command.name(), &args) {
            self.uses = true;
            self.add(Node::SomeReturned, Node::Used);
        }
        if runs_a_body || (1..command.argv.len()).any(|word| scan.runs(statement, word)) {
            let results = [Node::Body(file, index), Node::Script, Node::SomeReturned];
            let count = if runs_a_body { 2 } else { 3 };
            // The body of a `catch` gives its variable a value, a loop's doesn't.
            if !traits.contains(Traits::HAS_LOOP_BODY) {
                self.add_all(&results[..count], &written);
                // The message of `catch {name 1 2} message` can hold the name.
                let mut edits = scan.file.edits.iter();
                if matches!(self.program.target.kind, Kind::Procedure(_))
                    && edits.any(|edit| contains(command.span, edit.start()))
                {
                    self.add_all(&[Node::Listed], &written);
                }
            }
            self.add_all(&results[..count], std::slice::from_ref(result));
        }
        // `upvar`: two names of one variable.
        self.add_all(&written.clone(), &written);
        // `info level 0` gives a call, `info level` a number.
        let gives_a_call =
            traits.contains(Traits::REFLECTS_COMMAND_NAMES | Traits::CURRENT_FRAME_INTROSPECTION);
        let holds_a_name = gives_a_call || !scan.tells_no_name(statement);
        if holds_a_name {
            self.add_all(&written, std::slice::from_ref(result));
            let reflects = traits.contains(Traits::REFLECTS_COMMAND_NAMES);
            if traits.contains(Traits::INTROSPECTS_BY_NAME) && !reflects {
                self.add(Node::AnyVariable, result.clone());
            }
            if gives_a_call {
                if self.methods.iter().any(|method| method.scope == scope) {
                    self.own_calls.push(result.clone());
                }
                let callables = self.procedures.values().flatten().chain(&self.methods);
                let is_own = args.get(1) == Some(&"0");
                let words: Vec<Node> = callables
                    .filter(|known| !is_own || known.scope == scope)
                    .flat_map(|known| self.parameters(known))
                    .collect();
                self.add_all(&words, std::slice::from_ref(result));
            }
            let gives_names = registry.get(command.name()).is_some_and(|spec| {
                let sub = args.first().and_then(|word| spec.resolve_subcommand(word));
                sub.is_some_and(|sub| !sub.mutator)
            });
            if reflects && gives_names {
                self.add(Node::AnyCommand, result.clone());
            }
            if scan.lists_names(statement) {
                self.add(Node::Listed, result.clone());
            }
        }
        // A test compares what its body gives with the result that it expects.
        let compares_its_body = registry
            .get(command.name())
            .is_some_and(|spec| spec.expected_completion.is_some());
        if compares_its_body {
            self.add(Node::Body(file, index), Node::Compared(file, index));
        }
        if !holds_a_name || runs_a_body || compares_its_body {
            for word in 1..command.argv.len() {
                self.add(Node::Word(file, index, word), Node::Compared(file, index));
            }
        }
        self.add_default_values(scan, (file, index));
        let is_sentence = |text: &str| text.contains(char::is_whitespace);
        let is_error = raises_an_error(registry, command.name(), &args);
        // `list source $file`
        let lists_a_file = registry
            .get(command.name())
            .is_some_and(|spec| spec.inline_codegen_hook == Some(InlineCodegenHookId::List))
            && args.first().is_some_and(|head| scan.is_file_command(head));
        for (word, text) in command.texts.iter().enumerate().skip(1) {
            let is_condition = runs_a_body && has(word, &[ArgRole::Expr]);
            let is_message = is_error && is_sentence(text);
            let is_number = has(word, &[ArgRole::Expr]) && gives_a_number(text);
            let is_file = word > 1 && lists_a_file;
            if is_condition || is_number || is_message || is_file || has(word, &WRITTEN) {
                continue;
            }
            let word = [Node::Word(file, index, word)];
            if holds_a_name {
                self.add_all(&word, std::slice::from_ref(result));
            }
            self.add_all(&word, &written);
        }
    }

    fn add_write(&mut self, (file, statement): (usize, usize), name: &str, value: Option<usize>) {
        self.writes
            .entry(plain_name(name))
            .or_default()
            .push(Write {
                file,
                statement,
                name: name.to_owned(),
                value,
            });
    }

    /// The variables whose name a procedure gets for an `upvar`.
    fn add_writes_by_name(&mut self, at: (usize, usize), statement: &'p Statement) {
        let texts = &statement.command.texts;
        let by_name = &self.by_name;
        let procedures = &self.procedures[tcl_syntax::naming::key_tail(statement.command.name())];
        let written: Vec<&str> = procedures
            .iter()
            .flat_map(|procedure| {
                let (file, start) = procedure.scope;
                procedure
                    .parameters
                    .iter()
                    .zip(&texts[1..])
                    .filter(move |(name, _)| {
                        let name = (file, (file, start), (**name).clone());
                        by_name.contains(&name)
                    })
                    .map(|(_, word)| word.as_str())
            })
            .collect();
        let scope = self.scope_at(at.0, statement.command.span.start());
        for name in written {
            if !tcl_compiler::naming::is_dynamic_word(name) {
                // No other word has to name this variable: `set $n` can read it.
                let variable = self.variable(scope, &bare_name(name));
                self.variables.insert(variable);
            }
            self.add_write(at, name, None);
        }
    }

    /// The default values of a procedure's parameters.
    fn add_default_values(&mut self, scan: &Scan<'_, '_>, (file, index): (usize, usize)) {
        let statement = &scan.file.statements[index];
        let command = &statement.command;
        for word in 1..command.argv.len() {
            if !scan.has_role(statement, word, &[ArgRole::ParamList]) {
                continue;
            }
            let own: Vec<Node> = self
                .procedures
                .values()
                .flatten()
                .filter(|known| known.scope.0 == file && contains(command.span, known.scope.1))
                .flat_map(|known| self.parameters(known))
                .collect();
            self.add_all(&[Node::Word(file, index, word)], &own);
        }
    }

    fn add_all(&mut self, from: &[Node], to: &[Node]) {
        for from in from {
            for to in to {
                self.add(from.clone(), to.clone());
            }
        }
    }

    /// The arguments of a call on an object go to the parameters of the
    /// methods with that name, or of the constructors.
    fn add_method_call(&mut self, statement: &Statement, words: &[Node], result: &Node) {
        let command = &statement.command;
        let called = command.texts.get(1).map_or("", String::as_str);
        let is_computed = command.argv.get(1).is_some_and(|token| {
            token.kind != TokenType::Str && tcl_compiler::naming::is_dynamic_word(called)
        });
        if is_computed || tcl_compiler::naming::is_dynamic_word(command.name()) {
            self.add(Node::SomeReturned, result.clone());
        }
        if is_computed {
            self.add_all(words, &[Node::SomeParameter]);
            return;
        }
        let is_constructor = |name: &str| name.is_empty() || name.starts_with('<');
        let mut parameters = Vec::new();
        let mut results = Vec::new();
        for method in &self.methods {
            if method.name == called || is_constructor(method.name) {
                parameters.extend(self.parameters(method));
            }
            if method.name == called {
                results.push(Node::Returned(method.scope));
            }
        }
        self.add_all(words, &parameters);
        self.add_all(&results, std::slice::from_ref(result));
    }
}

/// The nodes of `start`, and all nodes behind them.
fn reached(edges: &HashMap<&Node, Vec<&Node>>, start: &[&Node]) -> HashSet<Node> {
    let mut seen: HashSet<Node> = start.iter().copied().cloned().collect();
    let mut open = start.to_vec();
    while let Some(node) = open.pop() {
        for next in edges.get(node).into_iter().flatten() {
            if !seen.contains(*next) {
                seen.insert((*next).clone());
                open.push(next);
            }
        }
    }
    seen
}

/// Whether a call gives an ensemble an `-unknown` handler, whose result is run
/// as a call.
fn sets_an_unknown_handler(registry: &CommandRegistry, name: &str, args: &[&str]) -> bool {
    let sub = args
        .first()
        .and_then(|word| registry.get(name)?.resolve_subcommand(word));
    sub.is_some_and(|sub| {
        let mut options = sub.options.iter();
        sub.analyser_hook == Some(AnalyserHookId::NamespaceEnsemble)
            && options.any(|option| {
                option.value_role() == Some(ArgRole::CommandPrefix) && args.contains(&option.name)
            })
    })
}

/// The name, the parameters and the body of the method that the statement of a
/// definition writes.
fn written_method(statement: &Statement) -> Option<(&str, &str, Span)> {
    let definition = statement.definition.as_ref()?;
    let member = definition.member?;
    let has = |wanted: ArgRole| member.arg_roles.iter().any(|(_, role)| *role == wanted);
    if member.kind != MemberKind::Flat
        || ![ArgRole::ParamList, ArgRole::Body]
            .map(has)
            .iter()
            .all(|has| *has)
    {
        return None;
    }
    let command = &statement.command;
    let [.., _, parameters, _] = command.texts.get(definition.at..)? else {
        return None;
    };
    let name = command.texts.get(definition.at + 1)?;
    let body = command
        .argv
        .last()
        .filter(|body| body.kind == TokenType::Str)?;
    Some((name, parameters, body.span))
}

/// Whether the command always ends with an error, so that its texts are a
/// message.
fn raises_an_error(registry: &CommandRegistry, head: &str, args: &[&str]) -> bool {
    // A sentence with a `$` would hide the options before it.
    let options: Vec<&str> = args
        .iter()
        .map(|text| {
            if text.contains(char::is_whitespace) {
                "-"
            } else {
                *text
            }
        })
        .collect();
    let returns = registry
        .get(head)
        .is_some_and(|spec| spec.lowering_hook == Some(LoweringHookId::Return));
    if returns {
        let words = InvocationArguments::literals(&options);
        return matches!(
            registry.return_completion(words),
            ReturnDecoding::Completes(returned) if returned.code == CompletionCode::Error
        );
    }
    registry.exact_invocation_completion(head, &options, None)
        == Some(ExactInvocationCompletion::Tcl(CompletionCode::Error))
}

/// Whether the expression gives a number and not one of its operands. Only
/// `a ? b : c` and an operand alone give an operand.
fn gives_a_number(expression: &str) -> bool {
    let mut depth = 0_u32;
    let mut has_operator = false;
    for c in expression.chars() {
        match c {
            '[' | '(' => depth += 1,
            ']' | ')' => depth = depth.saturating_sub(1),
            '?' | '"' | '{' => return false,
            '<' | '>' | '=' | '!' | '+' | '-' | '*' | '/' | '%' | '&' | '|' | '^' | '~'
                if depth == 0 =>
            {
                has_operator = true;
            }
            _ => {}
        }
    }
    has_operator
}

fn runs_a_body(scan: &Scan<'_, '_>, statement: &Statement) -> bool {
    (1..statement.command.argv.len()).any(|word| scan.has_role(statement, word, &[ArgRole::Body]))
}

/// Each statement in the order of the text, with the statement and the word
/// that it stands in.
fn nested(statements: &[Statement]) -> Vec<(usize, Option<(usize, usize)>)> {
    let mut order: Vec<usize> = (0..statements.len()).collect();
    order.sort_by_key(|index| {
        let at = statements[*index].command.span;
        (at.start(), std::cmp::Reverse(at.end()))
    });
    let mut around: Vec<usize> = Vec::new();
    let mut found = Vec::new();
    for index in order {
        let at = statements[index].command.span;
        while around.last().is_some_and(|outer| {
            let outer = statements[*outer].command.span;
            !contains(outer, at.start()) || outer == at
        }) {
            around.pop();
        }
        let outer = around.last().map(|outer| {
            let words = &statements[*outer].command.argv;
            let word = words
                .iter()
                .rposition(|token| token.span.start() <= at.start());
            (*outer, word.unwrap_or_default())
        });
        found.push((index, outer));
        around.push(index);
    }
    found
}

/// What gets the result of a command that stands in a word.
enum ResultOf {
    /// The word itself, for `[…]`.
    Word,
    /// The outer command's result, for `[…]` in an expression.
    Command,
    /// The caller, if it is the last one or a `return`.
    Script,
    /// Nothing says it, for the arms of a `switch`.
    Unknown,
}

fn result_in(scan: &Scan<'_, '_>, outer: &Statement, word: usize) -> ResultOf {
    if outer.command.argv[word].kind != TokenType::Str {
        ResultOf::Word
    } else if outer.definition.is_some() || scan.has_role(outer, word, &[ArgRole::Body]) {
        ResultOf::Script
    } else if scan.has_role(outer, word, &[ArgRole::Expr]) {
        ResultOf::Command
    } else {
        ResultOf::Unknown
    }
}

/// The names that a word writes itself, without its `$name` and `[…]`, whose
/// values come on their own ways.
fn names_in(text: &str, kind: TokenType) -> impl Iterator<Item = &str> {
    let is_code = kind != TokenType::Str;
    let mut depth = 0_u32;
    text.split_inclusive(|c: char| !is_name_part(c))
        .scan(' ', move |before, part| {
            let name = part.trim_end_matches(|c: char| !is_name_part(c));
            let end = part.chars().next_back().unwrap_or(' ');
            let is_text = !is_code || depth == 0 && *before != '$';
            match end {
                '[' => depth += 1,
                ']' => depth = depth.saturating_sub(1),
                _ => {}
            }
            // `${name}`.
            *before = if *before == '$' && end == '{' {
                '$'
            } else {
                end
            };
            Some(if is_text { name } else { "" })
        })
        .filter(|name| !name.is_empty())
        .flat_map(|name| [name, tcl_syntax::naming::key_tail(name)])
}

/// `a` of `a($k)`.
fn array_name(word: &str) -> &str {
    let element = word.split_once('(').filter(|_| word.ends_with(')'));
    element.map_or(word, |(array, _)| array)
}

/// The name in a word, without the `$` and the index of an array.
pub(super) fn bare_name(word: &str) -> String {
    let name = word.trim_matches(|c: char| matches!(c, '$' | '{' | '}' | '"'));
    name.split('(').next().unwrap_or(name).to_owned()
}

/// The last part of the name.
fn plain_name(word: &str) -> String {
    let name = bare_name(word);
    tcl_syntax::naming::key_tail(&name).to_owned()
}

fn is_name_part(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | ':')
}

/// The names behind each `$` of `text`, without the ones in brackets.
pub(super) fn variables_in(text: &str) -> Vec<String> {
    let mut depth = 0_u32;
    let mut names = Vec::new();
    for (at, c) in text.char_indices() {
        match c {
            '[' => depth += 1,
            ']' => depth = depth.saturating_sub(1),
            '$' if depth == 0 => {
                let rest = &text[at + 1..];
                let name = if let Some(braced) = rest.strip_prefix('{') {
                    braced.split('}').next().unwrap_or(braced)
                } else {
                    let end = rest.find(|c| !is_name_part(c)).unwrap_or(rest.len());
                    &rest[..end]
                };
                names.push(bare_name(name));
            }
            _ => {}
        }
    }
    names
}
