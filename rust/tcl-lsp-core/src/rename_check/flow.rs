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

use std::collections::{HashMap, HashSet};

use tcl_compiler::signature_scan::params::parse_param_list;
use tcl_compiler::var_scoping::is_scope_alias_call;
use tcl_lexer::{Span, TokenType};
use tcl_registry::completion::CompletionCode;
use tcl_registry::definer::MemberKind;
use tcl_registry::hooks::{AnalyserHookId, LoweringHookId};
use tcl_registry::invocation_words::InvocationArguments;
use tcl_registry::registry::ExactInvocationCompletion;
use tcl_registry::value_transfer::completion::ReturnDecoding;
use tcl_registry::{ArgRole, CommandRegistry, Traits};

use super::leftovers::{Scan, is_object_word};
use super::program::{Program, Statement};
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
    /// Every variable whose name some text holds, when it is written.
    SomeVariable,
    /// The same when it is read.
    SomeValue,
    /// What the procedure or method returns.
    Returned(Scope),
    /// What some procedure or method returns.
    SomeReturned,
    /// What a script gives that is no body of a command.
    Script,
    /// The parameters of the methods, for a method name that is computed.
    SomeParameter,
    /// The parameters of the procedures whose name some text holds.
    SomeArgument,
    /// A word that names or runs what it holds.
    Used,
    /// Nothing gets it.
    Nowhere,
}

/// The words of a definition, and code whose own words are read apart.
const DEFINING: [ArgRole; 3] = [ArgRole::Name, ArgRole::ParamList, ArgRole::Body];

const WRITTEN: [ArgRole; 3] = [ArgRole::VarWrite, ArgRole::VarCell, ArgRole::LoopVarList];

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
    /// The words of all texts, which can be used as names.
    named: HashSet<&'p str>,
    /// The words that can be a command that something runs later, or that gets
    /// another name.
    pub(super) words: HashSet<&'p str>,
    variables: HashSet<Node>,
    edges: HashMap<Node, Vec<Node>>,
    /// The procedures and methods that a later definition replaces.
    pub(super) replaced: HashSet<Scope>,
    pub(super) replaced_names: HashSet<&'p str>,
    /// What gets the name of a method or a class from the language.
    told: Vec<Node>,
    /// The same, with the file and the statement that asks for it.
    pub(super) asked: Vec<(usize, usize, Node)>,
    /// Whether some word is used as a name or run at all.
    uses: bool,
}

impl<'p, 'a> Flow<'p, 'a> {
    pub(super) fn of(program: &'p Program<'a>) -> Self {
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
            named: HashSet::new(),
            words: HashSet::new(),
            variables: HashSet::new(),
            edges: HashMap::new(),
            replaced: HashSet::new(),
            replaced_names: HashSet::new(),
            told: Vec::new(),
            asked: Vec::new(),
            uses: false,
        };
        for file in 0..program.files.len() {
            flow.add_callables(file);
            flow.add_names(file);
        }
        for file in 0..program.files.len() {
            flow.add_file(file);
        }
        flow.add_unknown_names();
        flow.add_doubtful_calls();
        flow
    }

    /// `$o $m`, where not every value of `o` has the class that is known.
    fn add_doubtful_calls(&mut self) {
        let mut found = Vec::new();
        for (index, file) in self.program.files.iter().enumerate() {
            let scan = Scan {
                program: self.program,
                file,
            };
            for (at, statement) in file.statements.iter().enumerate() {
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

    /// Which names other frames can use, and which words can be names.
    fn add_names(&mut self, index: usize) {
        let program = self.program;
        let file = &program.files[index];
        let scan = Scan { program, file };
        let registry = file.document.registry;
        for statement in &file.statements {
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
            for (word, text) in texts.iter().enumerate().skip(1) {
                if !defines && !scan.has_role(statement, word, &[ArgRole::Body]) {
                    let first = text.split_whitespace().next().unwrap_or_default();
                    self.words.insert(tcl_syntax::naming::key_tail(first));
                }
                if links {
                    let scope = self.scope_at(index, statement.command.span.start());
                    let names = text.split_whitespace().map(plain_name);
                    self.links.extend(names.map(|name| (index, scope, name)));
                    let names = variables_in(text).into_iter();
                    self.by_name
                        .extend(names.map(|name| (index, scope, plain_name(&name))));
                    self.shared.extend(text.split_whitespace().map(plain_name));
                }
                if shifts {
                    let parts = text.split(|c: char| !is_name_part(c));
                    self.shared.extend(parts.map(plain_name));
                }
                for name in variables_in(text) {
                    if name.contains("::") {
                        self.shared.insert(plain_name(&name));
                    }
                }
                if scan.has_role(statement, word, &WRITTEN) {
                    let qualified = text.split_whitespace().filter(|name| name.contains("::"));
                    self.shared.extend(qualified.map(plain_name));
                } else if !declares && !scan.has_role(statement, word, &DEFINING) {
                    self.named.extend(text.split(|c: char| !is_name_part(c)));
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
        for (name, procedures) in &self.procedures {
            if self.named.contains(name) {
                for procedure in procedures {
                    let parameters = self.parameters(procedure);
                    open.extend(parameters.map(|to| (Node::SomeArgument, to)));
                }
            }
        }
        for variable in &self.variables {
            let Node::Variable(_, name) = variable else {
                continue;
            };
            if self.named.contains(name.as_str()) {
                open.push((Node::SomeVariable, variable.clone()));
                open.push((variable.clone(), Node::SomeValue));
            }
        }
        for (from, to) in open {
            self.add(from, to);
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

    fn variable(&self, scope: Scope, name: &str) -> Node {
        let is_shared = name.contains("::") || self.shared.contains(name);
        Node::Variable((!is_shared).then_some(scope), plain_name(name))
    }

    fn add(&mut self, from: Node, to: Node) {
        if from != to {
            for node in [&from, &to] {
                if matches!(node, Node::Variable(..)) {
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
            || self.reaches(Node::Word(file, index, word))
    }

    fn reaches(&self, start: Node) -> bool {
        self.reached([start]).contains(&Node::Used)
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
        if self.told.is_empty() {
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
                return meets(word);
            }
            let words = 1..statement.command.argv.len();
            scan.tells_no_name(statement) && words.filter(|other| *other != word).any(meets)
        })
    }

    /// Whether no code of the program says what the command does.
    fn is_outside_call(&self, file: usize, statement: &Statement) -> bool {
        let document = self.program.files[file].document;
        let head = statement.command.name();
        document.registry.get(head).is_none()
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
        let outer = |(index, outer): &(usize, Option<_>)| Some((*index, (*outer)?));
        self.places.push(places.iter().filter_map(outer).collect());
        let mut results: HashMap<usize, Node> = HashMap::new();
        for (index, outer) in places {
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
                    ResultOf::Command => around.clone(),
                    ResultOf::Script
                        if last[&(outer, word)] != index
                            && !scan.leaves_script(&statements[index]) =>
                    {
                        Node::Nowhere
                    }
                    ResultOf::Script => {
                        let at = statements[index].command.span.start();
                        Node::Returned(self.scope_at(file, at))
                    }
                    ResultOf::Unknown => Node::Script,
                }
            });
            if scan.tells_a_name(&statements[index]) {
                self.told.push(result.clone());
                let in_word = outer.map(|(outer, word)| Node::Word(file, outer, word));
                for node in std::iter::once(result.clone()).chain(in_word.clone()) {
                    self.asked.push((file, index, node));
                }
                self.told.extend(in_word);
            }
            if statements[index].definition.is_none() {
                self.add_statement(&scan, (file, index), &result);
            }
            results.insert(index, result);
        }
        for (index, statement) in statements.iter().enumerate() {
            for word in scan.computed_uses(statement) {
                self.uses = true;
                self.add(Node::Word(file, index, word), Node::Used);
            }
            self.add_reads(&scan, (file, index));
        }
    }

    /// `$v` in a word gives the word the value of `v`.
    fn add_reads(&mut self, scan: &Scan<'_, '_>, (file, index): (usize, usize)) {
        let statement = &scan.file.statements[index];
        let command = &statement.command;
        let scope = self.scope_at(file, command.span.start());
        for (word, (token, text)) in command.argv.iter().zip(&command.texts).enumerate() {
            let is_value = scan.has_role(statement, word, &[ArgRole::Expr]);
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
        let Some(spec) = registry.get(head) else {
            self.add_all(&words, std::slice::from_ref(result));
            if tcl_compiler::naming::is_dynamic_word(head) {
                self.add_all(&words, &[Node::SomeArgument]);
            }
            self.add_method_call(statement, &words, result);
            return;
        };
        if spec.definition_body.is_some() || scan.is_self(statement) {
            self.add_method_call(statement, &words, result);
        }
        if spec.traits.contains(Traits::TCLOO_NEXT_CHAIN) {
            self.add_all(&words, &[Node::SomeParameter]);
            self.add(Node::SomeReturned, result.clone());
        }
        self.add_command(scan, (file, index), result);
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
        let mut written = Vec::new();
        let links = is_scope_alias_call(registry, command.name(), &command.texts[1..]);
        let hook = registry
            .get(command.name())
            .and_then(|spec| spec.lowering_hook);
        for (word, text) in command.texts.iter().enumerate().skip(1) {
            if !has(word, &WRITTEN) {
                continue;
            }
            let value = match hook {
                Some(LoweringHookId::Set) => Some(2),
                Some(LoweringHookId::Variable) => Some(word + 1),
                _ => None,
            }
            .filter(|value| *value < command.texts.len());
            for name in text.split_whitespace() {
                if !links || value.is_some() {
                    self.add_write((file, index), name, value);
                }
                written.push(if tcl_compiler::naming::is_dynamic_word(name) {
                    Node::SomeVariable
                } else {
                    self.variable(scope, &bare_name(name))
                });
            }
        }
        let makes_variables = registry
            .get(command.name())
            .and_then(|spec| spec.resolve_subcommand(args.first()?))
            .is_some_and(|sub| sub.analyser_hook == Some(AnalyserHookId::DictWith));
        if makes_variables {
            self.add_all(&written.clone(), &[Node::SomeVariable]);
        }
        if written.contains(&Node::SomeVariable)
            || (1..command.argv.len()).any(|word| {
                has(word, &[ArgRole::VarRead])
                    && tcl_compiler::naming::is_dynamic_word(&command.texts[word])
            })
        {
            written.push(Node::SomeValue);
        }
        if runs_a_body || (1..command.argv.len()).any(|word| scan.runs(statement, word)) {
            let results = [Node::Returned(scope), Node::Script, Node::SomeReturned];
            let count = if runs_a_body { 2 } else { 3 };
            self.add_all(&results[..count], &written);
            self.add_all(&results[..count], std::slice::from_ref(result));
        }
        // `upvar`: two names of one variable.
        self.add_all(&written.clone(), &written);
        let holds_a_name = !scan.tells_no_name(statement);
        if holds_a_name {
            self.add_all(&written, std::slice::from_ref(result));
        }
        let is_sentence = |text: &str| text.contains(char::is_whitespace);
        let is_error = raises_an_error(registry, command.name(), &args);
        for (word, text) in command.texts.iter().enumerate().skip(1) {
            let is_condition = runs_a_body && has(word, &[ArgRole::Expr]);
            let is_message = is_error && is_sentence(text);
            if is_condition || is_message || has(word, &WRITTEN) {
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
                        let name = (file, (file, start), (**name).to_owned());
                        by_name.contains(&name)
                    })
                    .map(|(_, word)| word.as_str())
            })
            .collect();
        for name in written {
            self.add_write(at, name, None);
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
fn variables_in(text: &str) -> Vec<String> {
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
