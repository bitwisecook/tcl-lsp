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

//! The places where a rename leaves the old name and the program can still
//! run it or use it as a name.

use tcl_compiler::analyser::class_hierarchy::resolve_written_class_name;
use tcl_compiler::analyser::types::is_computed_class_name;
use tcl_compiler::naming::is_dynamic_word;
use tcl_lexer::{Span, TokenType};

use tcl_registry::definer::{
    DefinerFamily, DefinitionBodyGrammar, MemberEffect, MemberReceiver, MemberRefKind,
    TclOoDefinitionSide,
};
use tcl_registry::hooks::InlineCodegenHookId;
use tcl_registry::types::TclType;
use tcl_registry::{ArgRole, MethodDispatchKind, Traits};

use super::flow::LazyFlow;
use super::new_name::lists_members;
use super::program::{Definition, Family, File, Kind, Program, Statement, Variable};
use super::{Finding, word_places};
use crate::definition::{self as def, MethodBucket};
use crate::member_sites::contains;

/// What an unchanged old name means for the rename.
pub(super) enum Verdict {
    /// Another thing of the same name, or a text that only a reader sees.
    Harmless,
    /// It can only matter if the program takes a name or a call from a value.
    Text,
    /// It can only matter if the frame of the renamed local variable takes a
    /// name or a call from a value.
    TextForTheFrame,
    /// It can only matter if the program puts it behind a namespace and calls
    /// the path: `app::$name`.
    TextForAPath,
    /// It can only matter if the program compares it with the names it has.
    Case,
    /// The program runs it or looks it up, for this reason.
    Used(&'static str),
}

const UNCERTAIN: &str = "nothing proves that this call always reaches the renamed method";
const UNCERTAIN_OPTION: &str = "nothing proves that this object always has the renamed property";
const COMPARED: &str = "the old name stands in a text that the program can compare with the name \
                        of a class or method";
pub(super) const RUN: &str = "the old name stands in a text that the program runs";
pub(super) const NAMES: &str = "the old name stands here as a name that the program looks up";
const CALLS: &str = "nothing proves that this call reaches another method";
const DEFINES: &str = "this statement names the method too, and the rename does not change it";
const PASSES: &str = "this method passes its call on to the renamed one, and the rename does not \
                      change its name";
const ANSWERS: &str = "this method answers calls of the renamed one, and the rename does not \
                       change its name";
const OTHER_SIDE: &str = "the class and its instances each have a method of this name, and this \
                          statement names the other one";
pub(super) const VARIABLE: &str =
    "this place can name the same variable, and the rename does not change it";
pub(super) const COMPUTED: &str = "the old name stands in a text, and the program takes names or calls from \
                        values that it computes, so it can use this one";

const LISTED: &str = "the program compares this text with names that it looks up";

/// The roles of words that hold code.
pub(super) const CODE: [ArgRole; 4] = [
    ArgRole::Body,
    ArgRole::OpaqueScript,
    ArgRole::LambdaLiteral,
    ArgRole::CommandPrefix,
];

/// The first place that forbids the rename.
pub(super) fn find(flow: &LazyFlow<'_, '_>) -> Option<Finding> {
    let program = flow.program;
    program.files.iter().enumerate().find_map(|(index, file)| {
        let scan = Scan { program, file };
        let mut lists = None;
        scan.places().find_map(|place| {
            let reason = match scan.verdict(&place) {
                Verdict::Harmless => {
                    let (object, offset) = scan.object_before(&place)?;
                    let flow = flow.get();
                    let can_be_own = flow.is_own_again && object.starts_with(['$', '[']);
                    if !can_be_own && flow.is_certain(index, object, offset) {
                        return None;
                    }
                    CALLS
                }
                Verdict::Used(reason) => reason,
                Verdict::Case => flow
                    .get()
                    .is_compared_with_names(index, place.span.start())
                    .then_some(LISTED)?,
                Verdict::TextForTheFrame => flow
                    .get()
                    .reaches_the_frame(index, place.span.start())
                    .then_some(COMPUTED)?,
                Verdict::TextForAPath => flow
                    .get()
                    .reaches_a_path(index, place.span.start())
                    .then_some(COMPUTED)?,
                Verdict::Text => {
                    // A list of the program's names can be compared with it.
                    let compared = *lists.get_or_insert_with(|| {
                        let mut statements = file.statements.iter();
                        statements.any(|statement| lists_members(file, statement))
                    });
                    let flow = flow.get();
                    let at = place.span.start();
                    if compared || flow.reaches_use(index, at) {
                        COMPUTED
                    } else if flow.is_compared(index, at) {
                        COMPARED
                    } else {
                        flow.is_compared_with_names(index, at).then_some(LISTED)?
                    }
                }
            };
            Some(Finding {
                file: index,
                span: Some(place.span),
                reason: reason.to_owned(),
            })
        })
    })
}

/// A word of a class definition that the rename changes, although it names the
/// method of the same name on the other side of the class.
pub(super) fn edits_the_other_side(program: &Program<'_>) -> Option<Finding> {
    let Kind::Method(family) = &program.target.kind else {
        return None;
    };
    program.files.iter().enumerate().find_map(|(index, file)| {
        let scan = Scan { program, file };
        let mut edits = file.edits.iter().take_while(|_| program.goes_on());
        let edit = edits.find(|edit| {
            file.statement_at(edit.start())
                .and_then(|(statement, word)| {
                    let definition = statement.definition.as_ref()?;
                    (Scan::word(statement, word) == program.target.name)
                        .then(|| scan.is_on_the_other_side(family, definition))
                })
                .unwrap_or(false)
        })?;
        Some(Finding {
            file: index,
            span: Some(*edit),
            reason: OTHER_SIDE.to_owned(),
        })
    })
}

/// A call that the rename changes, on an object that can be another one than
/// the renamed method's.
pub(super) fn uncertain_edit(flow: &LazyFlow<'_, '_>) -> Option<Finding> {
    let program = flow.program;
    let (classes, reason) = match &program.target.kind {
        Kind::Method(family) => (&family.classes, UNCERTAIN),
        Kind::Property(classes) => (classes, UNCERTAIN_OPTION),
        _ => return None,
    };
    let has_other_answers = program.has_other_answers();
    let is_replaced = program.replaces_an_object();
    let is_run_alone = program.has_empty_results() && program.is_command(&program.target.name);
    program.files.iter().enumerate().find_map(|(index, file)| {
        let scan = Scan { program, file };
        let mut edits = file.edits.iter().take_while(|_| program.goes_on());
        let edit = edits.find(|edit| {
            file.statement_at(edit.start())
                .and_then(|(statement, word)| {
                    let (object, offset) = scan.object_in_front(statement, word)?;
                    let expands = statement.command.expand_word.as_ref();
                    let is_expanded = expands.is_some_and(|words| words.first() == Some(&true));
                    let is_replaced = is_replaced && object.starts_with(['$', '[']);
                    let can_be_other =
                        has_other_answers || is_replaced || is_run_alone && is_expanded;
                    (can_be_other || scan.can_hold_a_command(object)).then_some((
                        object,
                        offset,
                        can_be_other,
                    ))
                })
                .is_some_and(|(object, offset, can_be_other)| {
                    let flow = flow.get();
                    if !can_be_other {
                        return !flow.holds_objects(index, object, offset);
                    }
                    let known = file.document.receiver(object, offset);
                    is_replaced && object.starts_with(['$', '['])
                        || known.is_some_and(|(class, _)| !program.is_related(&class, classes))
                        || !flow.is_certain(index, object, offset)
                })
        })?;
        Some(Finding {
            file: index,
            span: Some(*edit),
            reason: reason.to_owned(),
        })
    })
}

/// The types of results that hold no text of an argument.
const NAMELESS: [TclType; 5] = [
    TclType::Int,
    TclType::Double,
    TclType::Boolean,
    TclType::Numeric,
    TclType::Channel,
];

/// One place where a file still writes the old name.
pub(super) struct Place<'a> {
    pub(super) span: Span,
    /// The command whose own word holds it, and which word.
    pub(super) statement: &'a Statement,
    pub(super) index: usize,
    /// The word is the name and nothing else, apart from quotes.
    pub(super) whole: bool,
}

/// Whether the first letter of `name` belongs to a backslash at the end of
/// `before`, as in `\name`: Tcl puts a line end and `ame` there.
fn starts_in_an_escape(before: &str, name: &str) -> bool {
    let backslashes = before.len() - before.trim_end_matches('\\').len();
    backslashes % 2 == 1 && name.starts_with(['a', 'b', 'f', 'n', 'r', 't', 'v'])
}

#[derive(Clone, Copy)]
pub(super) struct Scan<'p, 'a> {
    pub(super) program: &'p Program<'a>,
    pub(super) file: &'p File<'a>,
}

impl<'p> Scan<'p, '_> {
    fn places(&self) -> impl Iterator<Item = Place<'p>> {
        let file = self.file;
        let name = self.program.target.name.as_str();
        let source = file.document.source;
        let places = word_places(source, name).take_while(|_| self.program.goes_on());
        places.filter_map(move |at| {
            let start = u32::try_from(at).ok()?;
            let span = Span::new(start, start + u32::try_from(name.len()).ok()?);
            if file.is_edited(span) || crate::inert_text::offset_in_comment(source, start) {
                return None;
            }
            let (statement, index) = file.statement_at(start)?;
            let is_replaced = statement.command.argv[index].kind != TokenType::Str;
            if is_replaced && starts_in_an_escape(&source[..at], name) {
                return None;
            }
            let whole = statement
                .command
                .texts
                .get(index)
                .is_some_and(|text| text == name)
                && !source[..at].ends_with('$')
                && !source[..at].ends_with("${");
            Some(Place {
                span,
                statement,
                index,
                whole,
            })
        })
    }

    pub(super) fn verdict(&self, place: &Place<'_>) -> Verdict {
        let verdict = self.verdict_here(place);
        match verdict {
            Verdict::Used(_) => verdict,
            _ => self.passed_verdict(place).unwrap_or(verdict),
        }
    }

    /// The verdict on a place, by the statement that has it as a word.
    pub(super) fn verdict_here(&self, place: &Place<'_>) -> Verdict {
        match &self.program.target.kind {
            Kind::Class(class) => self.class_verdict(class, place),
            Kind::Procedure(command) => self.procedure_verdict(command, place),
            Kind::Namespace(namespace) => self.namespace_verdict(namespace, place),
            Kind::Cell(cell) => self.cell_verdict(cell, place),
            Kind::Method(family) => self.method_verdict(family, place),
            Kind::Property(classes) => self.property_verdict(classes, place),
            Kind::Variable(variable) => self.variable_verdict(variable, place),
        }
    }

    pub(super) fn before(&self, place: &Place<'_>) -> &str {
        &self.file.document.source[..place.span.start() as usize]
    }

    /// Whether the name can be one word of code or of a list where it stands,
    /// and not a part of another word such as `<name>` or `name.tcl`.
    /// A member has no qualified name, so `ns::name` is not one.
    pub(super) fn is_element(&self, place: &Place<'_>) -> bool {
        let source = self.file.document.source;
        let qualified = matches!(
            self.program.target.kind,
            Kind::Class(_)
                | Kind::Procedure(_)
                | Kind::Namespace(_)
                | Kind::Cell(_)
                | Kind::Variable(_)
        );
        let is_array = matches!(self.program.target.kind, Kind::Cell(_) | Kind::Variable(_));
        let ends =
            |c: char| c.is_whitespace() || "\"{}[]);,|\\".contains(c) || (qualified && c == ':');
        // `$name+1` is a use, whatever follows.
        if self.before(place).ends_with('$') {
            return true;
        }
        let mut before = self.before(place).chars().rev().peekable();
        // `id="name"` is no word either.
        let quoted = before.next_if_eq(&'"').is_some();
        let before = before.next();
        if quoted && before == Some('=') {
            return false;
        }
        let before = if quoted { None } else { before };
        let after = source[place.span.end() as usize..].chars().next();
        let is_option = matches!(self.program.target.kind, Kind::Property(_));
        before.is_none_or(|c| ends(c) || c == '$' || c == '(' || is_option && c == '-')
            && after.is_none_or(|c| ends(c) || is_array && c == '(')
    }

    /// Whether the name is a namespace of a longer name there (`::name::x`).
    fn is_qualifier(&self, place: &Place<'_>) -> bool {
        self.file.document.source[place.span.end() as usize..].starts_with("::")
    }

    /// Whether the name is a part of a pattern such as `*name*`.
    pub(super) fn in_a_pattern(&self, place: &Place<'_>) -> bool {
        let source = self.file.document.source;
        source[place.span.end() as usize..].starts_with(['*', '?'])
            || source[..self.path_of(place).0 as usize].ends_with(['*', '?'])
    }

    pub(super) fn case_verdict(&self, place: &Place<'_>) -> Verdict {
        match self.text_verdict(place) {
            Verdict::Harmless if !self.in_a_pattern(place) => Verdict::Harmless,
            _ => Verdict::Case,
        }
    }

    pub(super) fn is_variable_reference(&self, place: &Place<'_>) -> bool {
        let before = self.before(place).trim_end_matches("::");
        before.ends_with('$') || before.ends_with("${")
    }

    /// The word at `index` as the text of the file writes it.
    pub(super) fn word(statement: &Statement, index: usize) -> &str {
        statement
            .command
            .texts
            .get(index)
            .map_or("", String::as_str)
    }

    /// Whether a statement has both the variable in `object` and the name of a
    /// command among its words.
    fn can_hold_a_command(&self, object: &str) -> bool {
        let Some(name) = object.strip_prefix('$') else {
            return false;
        };
        self.file.statements.iter().any(|statement| {
            let words = &statement.command.texts[1..];
            words.iter().any(|word| word == name)
                && words.iter().any(|word| self.program.is_command(word))
        })
    }

    pub(super) fn has_role(&self, statement: &Statement, index: usize, roles: &[ArgRole]) -> bool {
        let Some(argument) = index.checked_sub(1) else {
            return false;
        };
        let args = arguments(statement);
        roles.iter().any(|role| {
            self.file
                .document
                .registry
                .arg_indices_for_role(statement.command.name(), &args, *role)
                .contains(&argument)
        })
    }

    /// The same, also for a list whose elements can have one of the roles:
    /// `rename {*}$names`.
    pub(super) fn can_have_role(
        &self,
        statement: &Statement,
        index: usize,
        roles: &[ArgRole],
    ) -> bool {
        let (registry, head) = (self.file.document.registry, statement.command.name());
        let flags = statement.command.expand_word.as_ref();
        self.has_role(statement, index, roles)
            || flags.is_some_and(|flags| flags.get(index) == Some(&true))
                && roles
                    .iter()
                    .any(|role| registry.may_have_arg_role(head, *role))
    }

    /// Whether the result of the command can hold no name.
    pub(super) fn tells_no_name(&self, statement: &Statement) -> bool {
        self.file
            .document
            .registry
            .get(statement.command.name())
            .and_then(|spec| spec.return_type_for_call(&arguments(statement)))
            .is_some_and(|result| NAMELESS.contains(&result))
    }

    /// Whether the command gives the name of a method or class that runs or
    /// that an object has.
    pub(super) fn tells_a_name(&self, statement: &Statement) -> bool {
        let asked = Self::word(statement, 1);
        let registry = self.file.document.registry;
        if asked.is_empty() {
            return false;
        }
        registry.get(statement.command.name()).is_some_and(|spec| {
            let of_the_call = spec.traits.contains(Traits::TCLOO_INTROSPECTION)
                && !spec.self_receiver_words.contains(&asked);
            let of_a_class = || {
                spec.traits.contains(Traits::REFLECTS_COMMAND_NAMES)
                    || spec.resolve_subcommand(asked).is_some_and(|sub| {
                        sub.traits.contains(Traits::REFLECTS_COMMAND_NAMES)
                            || !sub.sub_subcommands.is_empty()
                    })
            };
            of_the_call || matches!(self.program.target.kind, Kind::Class(_)) && of_a_class()
        })
    }

    /// What a text that is no name of its own does, by the command that gets
    /// it.
    pub(super) fn text_verdict(&self, place: &Place<'_>) -> Verdict {
        if !self.is_element(place) {
            return Verdict::Harmless;
        }
        let command = &place.statement.command;
        if self.is_shown(place) || self.is_ensemble_word(place) {
            return Verdict::Harmless;
        }
        if self.runs_in_a_child(place.statement, place.index) {
            return Verdict::Used(RUN);
        }
        let Some(spec) = self.file.document.registry.get(command.name()) else {
            return Verdict::Text;
        };
        let inert = [
            ArgRole::VarWrite,
            ArgRole::VarRead,
            ArgRole::VarCell,
            ArgRole::LoopVarList,
            ArgRole::ParamList,
            ArgRole::StaticVarList,
            ArgRole::Name,
        ];
        let is_namespace = !matches!(self.program.target.kind, Kind::Namespace(_))
            && self.has_role(place.statement, place.index, &[ArgRole::NamespaceName]);
        if !is_namespace && self.runs(place.statement, place.index) {
            return Verdict::Used(RUN);
        }
        if place.statement.is_a_guess {
            return Verdict::Text;
        }
        if is_namespace
            || self.has_role(place.statement, place.index, &inert)
            || self.is_fixed_word(command.name(), &arguments(place.statement), place.index)
        {
            return Verdict::Harmless;
        }
        // `list trace info variable $n` makes a call.
        let makes_a_call =
            spec.inline_codegen_hook == Some(InlineCodegenHookId::List) && place.index > 1 && {
                let args: Vec<&str> = command.texts.iter().skip(2).map(String::as_str).collect();
                let head = Self::word(place.statement, 1).trim_start_matches("::");
                self.is_fixed_word(head, &args, place.index - 1)
            };
        if makes_a_call {
            return Verdict::Harmless;
        }
        Verdict::Text
    }

    /// Whether a command that only shows its text to a reader gets the word.
    pub(super) fn is_shown(&self, place: &Place<'_>) -> bool {
        let head = place.statement.command.name();
        let tail = tcl_syntax::naming::key_tail(head);
        let is_own = || {
            let mut files = self.program.files.iter();
            files.any(|file| {
                let mut names = file.document.analysis.all_procs.keys();
                names.any(|name| tcl_syntax::naming::key_tail(name) == tail)
            })
        };
        let registry = self.file.document.registry;
        let argument = place.index.checked_sub(1);
        (registry.only_shows_text(head)
            || argument.is_some_and(|index| registry.describes_a_symbol(head, index)))
            && !is_own()
    }

    /// Whether the word is the subcommand of an ensemble that the program makes
    /// from procedures: `write field` runs `write::field`.
    fn is_ensemble_word(&self, place: &Place<'_>) -> bool {
        let head = Self::word(place.statement, 0);
        let is_procedure = |word: &str| {
            let exists = |name: &str| {
                let mut files = self.program.files.iter();
                files.any(|file| file.document.analysis.all_procs.contains_key(name))
            };
            let found = self.file.command_named(word, place.span.start(), exists);
            found.is_some()
        };
        place.whole
            && place.index == 1
            && !matches!(self.program.target.kind, Kind::Procedure(_))
            && !is_dynamic_word(head)
            && !is_procedure(head)
            && is_procedure(&format!("{head}::{}", self.program.target.name))
    }

    /// Whether the word at `index` of the call `head args…` is fixed by the
    /// command: a subcommand, an option, or a value that the registry lists for
    /// its place, as `r` is for `open`.
    fn is_fixed_word(&self, head: &str, args: &[&str], index: usize) -> bool {
        let registry = self.file.document.registry;
        let (Some(spec), Some(argument)) = (registry.get(head), index.checked_sub(1)) else {
            return false;
        };
        let fixed = [
            ArgRole::Option,
            ArgRole::Subcommand,
            ArgRole::Channel,
            ArgRole::Index,
            ArgRole::Keyword,
        ];
        let has_role = fixed.iter().any(|role| {
            let places = registry.arg_indices_for_role(head, args, *role);
            places.contains(&argument)
        });
        let word = args.get(argument).copied().unwrap_or_default();
        let sub_word = args.first().copied().unwrap_or_default();
        let is_operation = match argument {
            0 => spec.resolve_subcommand(word).is_some(),
            1 => registry.is_operation_word(head, sub_word, word),
            _ => false,
        };
        if has_role || is_operation {
            return true;
        }
        let at = |index: Option<usize>| index.and_then(|index| u8::try_from(index).ok());
        let of_command = at(Some(argument)).map(|index| spec.arg_values_at(index));
        let of_subcommand = spec
            .resolve_subcommand(sub_word)
            .zip(at(argument.checked_sub(1)))
            .map(|(sub, index)| sub.arg_values_at(index));
        let mut values = of_command.into_iter().chain(of_subcommand).flatten();
        values.any(|known| known.value == word)
    }

    /// Whether the command runs the word at `index` as code or as a part of
    /// it.
    pub(super) fn runs(&self, statement: &Statement, index: usize) -> bool {
        let runs_all = Traits::DYNAMIC_EVAL_BODY
            .union(Traits::PERFORMS_SUBSTITUTION)
            .union(Traits::SCRIPT_CONCATENATES_ARGS)
            .union(Traits::SCRIPT_APPENDS_LIST_ARGS)
            .union(Traits::EVALUATES_IN_SHIFTED_FRAME);
        let spec = self.file.document.registry.get(statement.command.name());
        let traits = spec.map(|spec| {
            spec.resolve_subcommand(Self::word(statement, 1))
                .map_or(spec.traits, |sub| sub.traits)
        });
        let method = Self::word(statement, 1);
        let object_runs_it = index > 1
            && DefinerFamily::ALL
                .iter()
                .any(|family| family.receiver_namespace_script_methods().contains(&method))
            && (self.is_self(statement)
                || is_object_word(statement.command.argv[0].kind)
                || self.receiver(statement).is_some());
        object_runs_it
            || self.runs_in_a_child(statement, index)
            || self
                .joined_script(statement)
                .is_some_and(|first| index >= first)
            || index > 0
                && (traits.is_some_and(|traits| traits.intersects(runs_all))
                    || self.has_role(statement, index, &CODE)
                    || self.gives_a_code_option(statement, index))
    }

    /// Whether the word is code behind options that a list gives, or such a
    /// list: `test a-1 text {*}$options -body $script`.
    fn gives_a_code_option(&self, statement: &Statement, index: usize) -> bool {
        let Some(flags) = &statement.command.expand_word else {
            return false;
        };
        let Some(spec) = self
            .file
            .document
            .registry
            .get(statement.command.name())
            .filter(|_| flags.iter().take(index + 1).any(|flag| *flag))
        else {
            return false;
        };
        if self.can_have_role(statement, index, &CODE) {
            return true;
        }
        let sub = spec.resolve_subcommand(Self::word(statement, 1));
        let mut options = spec
            .options
            .iter()
            .chain(sub.map_or(&[][..], |sub| sub.options))
            .filter(|option| {
                let roles = [option.value_role(), option.value_also_role()];
                roles.into_iter().flatten().any(|role| CODE.contains(&role))
            });
        index > 0 && options.any(|option| option.name == Self::word(statement, index - 1))
    }

    fn sources_a_file(&self, statement: &Statement) -> bool {
        self.is_file_command(statement.command.name())
    }

    pub(super) fn is_file_command(&self, name: &str) -> bool {
        let spec = self.file.document.registry.get(name);
        spec.is_some_and(|spec| spec.traits.contains(Traits::SOURCES_FILE))
    }

    /// The words of `statement` whose computed value is a name of the renamed
    /// kind, or code.
    pub(super) fn computed_uses(&self, statement: &Statement) -> Vec<usize> {
        let mut uses = self.computed_uses_here(statement);
        if let Some(call) = self.passed_call(statement) {
            let of_the_call = self.computed_uses_here(&call.statement).into_iter();
            let own = of_the_call.filter_map(|index| index.checked_sub(call.before));
            uses.extend(own.map(|index| index + call.from));
        }
        uses
    }

    fn computed_uses_here(&self, statement: &Statement) -> Vec<usize> {
        let command = &statement.command;
        let words = command.argv.len();
        let expanded = |index: usize| {
            command
                .expand_word
                .as_ref()
                .is_some_and(|flags| flags.get(index) == Some(&true))
        };
        let computed = |index: &usize| {
            command.argv.get(*index).is_some_and(|token| {
                expanded(*index)
                    || token.kind != TokenType::Str
                        && is_dynamic_word(Self::word(statement, *index))
            })
        };
        if let Some(definition) = &statement.definition {
            let mut names = self.definition_names(definition, words);
            if matches!(self.program.target.kind, Kind::Class(_)) && self.names_defined(statement) {
                names.push(1);
            }
            return names.into_iter().filter(computed).collect();
        }
        let mut uses: Vec<usize> = (1..words)
            .filter(computed)
            .filter(|index| self.runs(statement, *index))
            .filter(|_| !self.sources_a_file(statement))
            .collect();
        if expanded(0) {
            uses.push(0);
        }
        let receiver = || self.receiver(statement);
        let on_object = |index: usize| is_object_word(command.argv[index].kind);
        let with_roles = |roles: &[ArgRole]| -> Vec<usize> {
            (1..words)
                .filter(computed)
                .filter(|index| self.has_role(statement, *index, roles))
                .collect()
        };
        match &self.program.target.kind {
            Kind::Class(_) => {
                uses.extend(with_roles(&[
                    ArgRole::CommandName,
                    ArgRole::CommandNameProbe,
                ]));
                if self.names_defined(statement) && computed(&1) {
                    uses.push(1);
                }
                if on_object(0) && receiver().is_none_or(|(_, side)| side == MethodBucket::Class) {
                    uses.push(0);
                }
            }
            Kind::Procedure(_) => uses.extend(self.command_uses(statement, &computed)),
            Kind::Namespace(_) => uses.extend(self.namespace_uses(statement, &computed)),
            Kind::Cell(cell) => return self.cell_uses(cell, statement, uses, &computed),
            Kind::Method(family) => {
                if computed(&1)
                    && (on_object(0) || self.is_self(statement))
                    && receiver()
                        .is_none_or(|(class, _)| self.program.is_related(&class, &family.classes))
                {
                    uses.push(1);
                }
            }
            Kind::Property(classes) => {
                if (on_object(0) || self.is_self(statement) || receiver().is_some())
                    && receiver().is_none_or(|(class, _)| self.program.is_related(&class, classes))
                {
                    uses.extend((2..words).filter(computed));
                }
            }
            Kind::Variable(_) => uses.extend(with_roles(&[
                ArgRole::VarWrite,
                ArgRole::VarRead,
                ArgRole::VarCell,
            ])),
        }
        uses
    }

    /// Whether the statement calls a computed method on an object that is known
    /// by a class without the renamed one.
    pub(super) fn computed_call_elsewhere(&self, statement: &Statement) -> bool {
        let command = &statement.command;
        let is_computed = command.argv.get(1).is_some_and(|token| {
            token.kind != TokenType::Str && is_dynamic_word(Self::word(statement, 1))
        });
        matches!(self.program.target.kind, Kind::Method(_))
            && statement.definition.is_none()
            && is_computed
            && is_object_word(command.argv[0].kind)
            && !self.computed_uses(statement).contains(&1)
    }

    /// Whether the first argument is the class or object to define, as in
    /// `oo::define C method m {} {}`.
    fn names_defined(&self, statement: &Statement) -> bool {
        let spec = self.file.document.registry.get(statement.command.name());
        spec.and_then(|spec| spec.analyser_hook)
            .and_then(TclOoDefinitionSide::for_hook)
            .is_some()
    }

    /// The words of a definition statement that name something of the renamed
    /// kind.
    fn definition_names(&self, definition: &Definition, words: usize) -> Vec<usize> {
        let Some(member) = definition.member else {
            return Vec::new();
        };
        let all = || (definition.at + 1..words).collect();
        let all_if = |names: bool| if names { all() } else { Vec::new() };
        match &self.program.target.kind {
            Kind::Class(_) => all_if(member.all_args_ref == Some(MemberRefKind::Class)),
            Kind::Procedure(_) | Kind::Namespace(_) | Kind::Cell(_) => Vec::new(),
            Kind::Method(_) => match member.effect {
                MemberEffect::Callable {
                    name_slot: Some(slot),
                    ..
                }
                | MemberEffect::Forward {
                    name_slot: slot, ..
                } => vec![definition.at + 1 + usize::from(slot)],
                _ => all_if(member.all_args_ref == Some(MemberRefKind::Method)),
            },
            Kind::Property(_) | Kind::Variable(_) => all_if(member.all_args_var),
        }
    }

    /// Whether the statement ends the script around it, as `return` does.
    pub(super) fn leaves_script(&self, statement: &Statement) -> bool {
        let registry = self.file.document.registry;
        registry
            .get(statement.command.name())
            .is_some_and(|spec| spec.traits.contains(Traits::TERMINATES_BLOCK))
    }

    /// The object that the statement calls.
    pub(super) fn receiver(&self, statement: &Statement) -> Option<(String, MethodBucket)> {
        let head = statement.command.name();
        let offset = statement.command.span.start();
        let known = self.file.document.receiver(head, offset);
        if is_dynamic_word(head)
            || known
                .as_ref()
                .is_some_and(|(_, bucket)| *bucket == MethodBucket::Instance)
        {
            return known;
        }
        // Another file can have a class of that name in a nearer namespace.
        let classes = &self.program.hierarchy.classes;
        self.file
            .command_named(head, offset, |name| classes.contains_key(name))
            .map(|class| (class, MethodBucket::Class))
            .or(known)
    }

    /// Whether the statement calls an object by its name, and another one than
    /// `object`, which alone has the method.
    fn calls_another_object(&self, object: &str, statement: &Statement) -> bool {
        let head = statement.command.name();
        let tail = tcl_syntax::naming::key_tail;
        // `rename one two`, `oo::copy one two`
        let are_related = || {
            self.program.files.iter().any(|file| {
                file.statements.iter().any(|statement| {
                    let has = |name: &str| {
                        let mut words = statement.command.texts.iter().skip(1);
                        words.any(|word| tail(word) == tail(name))
                    };
                    has(head) && has(object)
                })
            })
        };
        !is_dynamic_word(head)
            && !def::is_self_dispatch_keyword(head)
            && tail(head) != tail(object)
            && !are_related()
    }

    /// Whether the word behind the head is the name of a method.
    fn calls_an_object(&self, statement: &Statement) -> bool {
        self.is_self(statement) || self.receiver(statement).is_some()
    }

    /// The computed object that a method's or option's name belongs to, and
    /// where it is written.
    fn object_before(&self, place: &Place<'p>) -> Option<(&'p str, u32)> {
        let is_option = matches!(self.program.target.kind, Kind::Property(_))
            && Self::word(place.statement, place.index).strip_prefix('-')
                == Some(self.program.target.name.as_str());
        (place.whole || is_option).then(|| self.object_in_front(place.statement, place.index))?
    }

    /// The same for the word at `index`; the options of an object follow its
    /// method.
    fn object_in_front(&self, statement: &'p Statement, index: usize) -> Option<(&'p str, u32)> {
        let command = &statement.command;
        let at = match self.program.target.kind {
            Kind::Method(_) => index.checked_sub(1)?,
            Kind::Property(_) if index > 1 => 0,
            _ => return None,
        };
        let object = command.texts.get(at)?;
        if statement.definition.is_some() || def::is_self_dispatch_keyword(object) {
            return self.defined_object(command.span.start());
        }
        let offset = command.argv.get(at)?.span.start();
        object
            .starts_with(['$', '['])
            .then_some((object.as_str(), offset))
    }

    /// The computed object that the code at `offset` defines something for:
    /// `oo::objdefine $o method m {} {my n}`.
    fn defined_object(&self, offset: u32) -> Option<(&'p str, u32)> {
        let around = self.file.statements.iter().filter(|statement| {
            let command = &statement.command;
            statement.definition.is_none()
                && contains(command.span, offset)
                && crate::member_sites::object_definition_statements(self.file.document, command)
                    .is_some()
        });
        let command = &around
            .max_by_key(|statement| statement.command.span.start())?
            .command;
        let object = command.texts.get(1)?;
        object
            .starts_with(['$', '['])
            .then_some((object.as_str(), command.span.start()))
    }

    pub(super) fn is_self(&self, statement: &Statement) -> bool {
        let head = statement.command.name();
        def::is_self_dispatch_keyword(head)
            || self
                .file
                .document
                .registry
                .dispatches_on_class_of_object(head)
    }

    // --- methods

    fn method_verdict(&self, family: &Family, place: &Place<'_>) -> Verdict {
        if self.is_variable_reference(place) || self.is_qualifier(place) {
            return Verdict::Harmless;
        }
        if let Some(definition) = &place.statement.definition {
            return self.method_in_definition(family, definition, place);
        }
        if let Some(maker) = self.unread_maker(place.statement)
            && self.is_element(place)
            && self.unread_class_may_have(family, &maker, place)
        {
            return Verdict::Used(DEFINES);
        }
        if !place.whole {
            return self.text_verdict(place);
        }
        if place.index == 0 {
            return Verdict::Harmless;
        }
        let command = &place.statement.command;
        if place.index == 1 && self.is_self(place.statement) {
            return if self.own_call_may_reach(family, place) {
                Verdict::Used(CALLS)
            } else {
                Verdict::Harmless
            };
        }
        if place.index == 1 {
            if let Some((class, bucket)) = self.receiver(place.statement) {
                let is_another = family
                    .object
                    .as_ref()
                    .is_some_and(|object| self.calls_another_object(object, place.statement));
                return if !is_another && self.call_may_reach(family, &class, bucket) {
                    Verdict::Used(CALLS)
                } else {
                    Verdict::Harmless
                };
            }
            let is_object = is_object_word(command.argv[0].kind)
                || command.single_token_word.first() == Some(&false)
                || self.may_be_new_object(place);
            if is_object {
                return if self.makes_another_object(place) {
                    Verdict::Harmless
                } else {
                    Verdict::Used(CALLS)
                };
            }
        }
        // `tailcall my m`, `eval $o m`: the word behind the object decides.
        let object = Self::word(place.statement, place.index - 1);
        if def::is_self_dispatch_keyword(object) {
            return if self.own_call_may_reach(family, place) {
                Verdict::Used(NAMES)
            } else {
                Verdict::Harmless
            };
        }
        let class = self
            .file
            .document
            .receiver(object, place.span.start())
            .map(|(class, bucket)| self.call_may_reach(family, &class, bucket));
        let gives_the_object = self.has_role(
            place.statement,
            place.index - 1,
            &[ArgRole::CommandName, ArgRole::CommandPrefix],
        );
        let class = class.or_else(|| gives_the_object.then_some(true));
        match (class, self.text_verdict(place)) {
            (Some(true), Verdict::Text) => Verdict::Used(NAMES),
            (Some(false), Verdict::Text | Verdict::Used(_)) => Verdict::Harmless,
            (_, verdict) => verdict,
        }
    }

    /// Whether `my m` here can run the method of the family, for an object of
    /// the enclosing class or of a class below it.
    fn own_call_may_reach(&self, family: &Family, place: &Place<'_>) -> bool {
        let offset = place.span.start();
        let Some((class_q, bucket)) = self
            .receiver(place.statement)
            .or_else(|| self.owner_class(offset))
            .or_else(|| {
                let before = Self::word(place.statement, place.index - 1);
                self.file.document.receiver(before, offset)
            })
        else {
            return true;
        };
        self.program
            .hierarchy
            .classes
            .keys()
            .filter(|class| self.program.hierarchy.mro_or_self(class).contains(&class_q))
            .any(|class| {
                self.call_may_reach(family, class, family.bucket)
                    || bucket == MethodBucket::Class
                        && self.call_may_reach(family, class, MethodBucket::Class)
            })
    }

    /// The class of the object whose own method holds `offset`.
    fn owner_class(&self, offset: u32) -> Option<(String, MethodBucket)> {
        let document = self.file.document;
        def::method_owner_at(document.analysis, document.source, offset)?
            .class
            .map(|(class, bucket)| (class.to_owned(), bucket))
    }

    fn call_may_reach(&self, family: &Family, class_q: &str, bucket: MethodBucket) -> bool {
        if bucket == MethodBucket::Class
            && family.bucket == MethodBucket::Instance
            && (self.class_object_has_one_of(class_q, &family.classes)
                || self.class_object_inherits_it(class_q, &family.classes))
        {
            return true;
        }
        let name = &self.program.target.name;
        let line = self.program.hierarchy.mro_or_self(class_q);
        let provider = line.iter().find(|class| {
            self.program.class(class).is_some_and(|class| match bucket {
                MethodBucket::Instance => class.methods.contains_key(name),
                MethodBucket::Class => class.class_methods.contains_key(name),
            })
        });
        match provider {
            Some(provider) => family.bucket == bucket && family.classes.contains(provider),
            None => self.program.is_related(class_q, &family.classes),
        }
    }

    /// Whether the class itself, as an object, has one of `classes` as a mixin
    /// (`self mixin M`, `oo::objdefine C mixin M`).
    fn class_object_has_one_of(&self, class_q: &str, classes: &[String]) -> bool {
        self.program.files.iter().any(|file| {
            let gives = |statement: &Statement| {
                let Some(definition) = &statement.definition else {
                    return false;
                };
                let offset = statement.command.span.start();
                let mut words = statement.command.texts.iter().skip(definition.at + 1);
                (definition.side == MethodBucket::Class || definition.class_q.is_none())
                    && definition
                        .member
                        .is_some_and(|member| member.all_args_ref == Some(MemberRefKind::Class))
                    && definition
                        .class_q
                        .as_ref()
                        .is_none_or(|class| class == class_q)
                    && words.any(|word| {
                        is_dynamic_word(word)
                            || file
                                .command_named(word, offset, |name| {
                                    self.program.class(name).is_some()
                                })
                                .is_some_and(|mixin| self.program.is_related(&mixin, classes))
                    })
            };
            file.statements.iter().any(gives)
        })
    }

    /// Whether the call's head is a name that no definition explains and that
    /// another command gets as an argument (`make obj` in front of `obj m`).
    fn may_be_new_object(&self, place: &Place<'_>) -> bool {
        let head = place.statement.command.name();
        let tail = tcl_syntax::naming::key_tail(head);
        !self
            .file
            .document
            .is_known_command(head, place.statement.command.span.start())
            && self.program.files.iter().any(|file| {
                file.statements.iter().any(|statement| {
                    statement
                        .command
                        .texts
                        .iter()
                        .skip(1)
                        .any(|word| tcl_syntax::naming::key_tail(word) == tail)
                })
            })
    }

    /// Whether the call's object is made by a class outside the family.
    fn makes_another_object(&self, place: &Place<'_>) -> bool {
        let document = self.file.document;
        let head = place.statement.command.name();
        let config = tcl_lexer::LexerConfig::for_profile(Some(document.dialect));
        let Some((class, words)) =
            tcl_compiler::value_shapes::parse_command_substitution_with_config(head, config)
        else {
            return false;
        };
        let offset = place.statement.command.span.start();
        words.first().is_some_and(|word| {
            document.registry.is_manufacturer_method(word)
                || self.is_unknown_class_method(&class, word, offset)
        }) && !class.contains(['$', '['])
            && !self
                .program
                .hierarchy
                .classes
                .values()
                .any(tcl_compiler::analyser::ClassDef::is_computed)
    }

    /// Whether nothing gives the class object the method `word`, so that the
    /// call is an error.
    fn is_unknown_class_method(&self, class: &str, word: &str, offset: u32) -> bool {
        let classes = &self.program.hierarchy.classes;
        let Some(class_q) = self
            .file
            .command_named(class, offset, |name| classes.contains_key(name))
        else {
            return false;
        };
        if is_dynamic_word(word)
            || self.program.files.iter().any(|file| {
                let mut records = file.document.analysis.object_methods.values().flatten();
                records.any(|record| record.def.name == word)
            })
        {
            return false;
        }
        self.program
            .hierarchy
            .mro_or_self(&class_q)
            .iter()
            .filter(|class| !self.program.is_language_class(class))
            .all(|class| {
                self.program.class(class).is_some_and(|class| {
                    !class.member_set_incomplete
                        && !class.inheritance_unknown
                        && class.class_methods.is_empty()
                        && self
                            .file
                            .document
                            .registry
                            .get(&class.metaclass)
                            .is_some_and(|spec| spec.traits.contains(Traits::IS_OO_METACLASS))
                })
            })
    }

    /// Whether an instance method of the family is a method of the class itself,
    /// which has no method of that name of its own.
    fn class_object_gets_it(&self, family: &Family, class_q: &str) -> bool {
        let name = &self.program.target.name;
        let has_its_own = self
            .program
            .class(class_q)
            .is_some_and(|class| class.class_methods.contains_key(name));
        !has_its_own
            && (self.class_object_has_one_of(class_q, &family.classes)
                || self.is_made_by_one_of(class_q, &family.classes)
                || self.is_made_unread(class_q, &family.classes))
    }

    /// The class of classes by which `statement` makes a class whose body the
    /// analysis didn't read: only other files tell that it makes classes.
    fn unread_maker(&self, statement: &Statement) -> Option<String> {
        let document = self.file.document;
        let head = statement.command.name();
        let maker_word = Self::word(statement, 1);
        if !document.registry.is_manufacturer_method(maker_word) {
            return None;
        }
        let maker = self
            .file
            .command_named(head, statement.command.span.start(), |name| {
                self.program.class(name).is_some()
            })?;
        let is_read = self.program.files.iter().any(|file| {
            let class = file.document.analysis.all_classes.get(&maker);
            class.is_some_and(|class| class.factory.is_some())
        });
        // The analysis reads no class without a name: `M new {…}`.
        let has_a_name = || {
            let grammar = self.grammar_of_made_classes(&maker)?;
            Some(
                grammar
                    .manufacturer(maker_word)?
                    .names_instance_at
                    .is_some(),
            )
        };
        has_a_name()
            .is_some_and(|has_a_name| !is_read || !has_a_name)
            .then_some(maker)
    }

    /// The grammar of the bodies of the classes that `maker` makes.
    fn grammar_of_made_classes(&self, maker: &str) -> Option<&'static DefinitionBodyGrammar> {
        let line = self.program.hierarchy.mro_or_self(maker);
        line.iter().find_map(|class| {
            let registry = self.file.document.registry;
            let spec = registry.get(class.trim_start_matches("::"))?;
            spec.definition_body
                .filter(|_| spec.traits.contains(Traits::IS_OO_METACLASS))
        })
    }

    /// Whether the word at `place`, in the body of a class that `maker` makes,
    /// can name the method of the family: the class has it from `maker`, or its
    /// instances have it from a class that the body names.
    fn unread_class_may_have(&self, family: &Family, maker: &str, place: &Place<'_>) -> bool {
        let Some(grammar) = self.grammar_of_made_classes(maker) else {
            return false;
        };
        let maker_word = Self::word(place.statement, 1);
        let name_at = grammar
            .manufacturer(maker_word)
            .and_then(|method| method.names_instance_at);
        if name_at.is_some_and(|at| usize::from(at) + 1 == place.index) {
            return false;
        }
        let document = self.file.document;
        let Some(body) = place.statement.command.argv.get(place.index) else {
            return false;
        };
        let statements = crate::references::definition_statements(
            document.source,
            document.dialect,
            crate::references::strip_outer_braces(document.source, body.span),
        );
        let classes_named = statements.iter().flat_map(|(command, _)| {
            command
                .texts
                .iter()
                .skip(1)
                .map(move |word| (command, word))
        });
        let has_a_class_of_the_family = classes_named.into_iter().any(|(command, word)| {
            let offset = command.span.start();
            self.file
                .command_named(word, offset, |name| self.program.class(name).is_some())
                .is_some_and(|class| self.program.is_related(&class, &family.classes))
        });
        // `method m {} {}` in the body is a method of the instances.
        let declares_its_own = || {
            statements.iter().any(|(command, at)| {
                let member = command.texts.get(*at).and_then(|word| grammar.member(word));
                member.is_some_and(|member| {
                    matches!(
                        member.effect,
                        MemberEffect::Callable {
                            receiver: MemberReceiver::Instance,
                            name_slot: Some(slot),
                            ..
                        } if command.argv.get(at + 1 + usize::from(slot))
                            .is_some_and(|name| contains(name.span, place.span.start()))
                    )
                })
            })
        };
        has_a_class_of_the_family
            || family.bucket == MethodBucket::Instance
                && self.program.is_related(maker, &family.classes)
                && !declares_its_own()
    }

    /// Whether a file makes `class_q` by one of `classes`, and the analysis
    /// didn't read it.
    fn is_made_unread(&self, class_q: &str, classes: &[String]) -> bool {
        let tail = tcl_syntax::naming::key_tail(class_q);
        self.program.files.iter().any(|file| {
            let scan = Scan {
                program: self.program,
                file,
            };
            file.statements.iter().any(|statement| {
                tcl_syntax::naming::key_tail(Self::word(statement, 2)) == tail
                    && scan
                        .unread_maker(statement)
                        .is_some_and(|maker| self.program.is_related(&maker, classes))
            })
        })
    }

    /// Whether the definition gives a class its own method over the one from
    /// the class that makes it.
    fn is_over_the_makers(&self, family: &Family, definition: &Definition) -> bool {
        family.bucket == MethodBucket::Instance
            && definition.side == MethodBucket::Class
            && definition.class_q.as_ref().is_some_and(|class| {
                self.is_made_by_a_known_one_of(class, &family.classes)
                    || self.is_made_unread(class, &family.classes)
            })
    }

    /// Whether the method that is defined at `place` uses `next`.
    fn passes_its_call_on(&self, place: &Place<'_>) -> bool {
        let registry = self.file.document.registry;
        let passes_on = |word: &String| {
            registry.method_dispatch_keyword(word) == Some(MethodDispatchKind::NextChain)
        };
        let Some(body) = place.statement.command.argv.last() else {
            return false;
        };
        self.file.statements.iter().any(|statement| {
            statement.definition.is_none()
                && contains(body.span, statement.command.span.start())
                && statement.command.texts.iter().any(passes_on)
        })
    }

    /// Whether the class itself has an instance method of `classes` from the
    /// class that makes it, and nothing of its own over it.
    fn class_object_inherits_it(&self, class_q: &str, classes: &[String]) -> bool {
        let name = &self.program.target.name;
        let line = self.program.hierarchy.mro_or_self(class_q);
        let has_its_own = line.iter().any(|provider| {
            self.program
                .class(provider)
                .and_then(|class| class.class_methods.get(name))
                .is_some_and(|method| provider == class_q || !method.is_self_method)
        });
        !has_its_own
            && (self.is_made_by_a_known_one_of(class_q, classes)
                || self.is_made_unread(class_q, classes))
    }

    fn is_made_by_a_known_one_of(&self, class_q: &str, classes: &[String]) -> bool {
        self.program.files.iter().any(|file| {
            let class = file.document.analysis.all_classes.get(class_q);
            class
                .and_then(|class| {
                    resolve_written_class_name(&class.metaclass, &self.program.hierarchy.classes)
                })
                .is_some_and(|maker| self.program.is_related(&maker, classes))
        })
    }

    /// Whether the class itself, as an object, is an instance of one of
    /// `classes` (`M create C {…}`), or of a class that nothing declares.
    fn is_made_by_one_of(&self, class_q: &str, classes: &[String]) -> bool {
        self.program.files.iter().any(|file| {
            let document = file.document;
            let Some(class) = document.analysis.all_classes.get(class_q) else {
                return false;
            };
            if document.registry.get(&class.metaclass).is_some() {
                return false;
            }
            resolve_written_class_name(&class.metaclass, &self.program.hierarchy.classes)
                .is_none_or(|metaclass| self.program.is_related(&metaclass, classes))
        })
    }

    /// Whether a definition acts on the side of its class that does not have
    /// the renamed method: `self export m` for a method of the instances,
    /// `export m` for a method that only the class itself has.
    fn is_on_the_other_side(&self, family: &Family, definition: &Definition) -> bool {
        let Some(class_q) = definition.class_q.as_ref() else {
            return false;
        };
        if family.object.is_some() || family.bucket == definition.side {
            return false;
        }
        if definition.side == MethodBucket::Class {
            return !self.class_object_gets_it(family, class_q);
        }
        let mut declared = family
            .classes
            .iter()
            .filter_map(|class| self.program.class(class))
            .filter_map(|class| class.class_methods.get(&self.program.target.name))
            .peekable();
        declared.peek().is_some() && declared.all(|method| method.is_self_method)
    }

    fn method_in_definition(
        &self,
        family: &Family,
        definition: &Definition,
        place: &Place<'_>,
    ) -> Verdict {
        let Some(slot) = place.index.checked_sub(definition.at + 1) else {
            return Verdict::Harmless;
        };
        let Some(member) = definition.member else {
            return Verdict::Text;
        };
        if !place.whole && !self.is_element(place) {
            return Verdict::Harmless;
        }
        // `oo::define $class` can define each class.
        let is_computed = |class: &String| is_computed_class_name(class);
        let concerns_family = || {
            definition.class_q.as_ref().is_none_or(|class| {
                self.program.is_related(class, &family.classes)
                    || is_computed(class)
                    || family.classes.iter().any(is_computed)
                    || family.bucket == MethodBucket::Instance
                        && definition.side == MethodBucket::Class
                        && self.class_object_gets_it(family, class)
            })
        };
        let used = |reason| {
            if concerns_family() && !self.is_on_the_other_side(family, definition) {
                Verdict::Used(reason)
            } else {
                Verdict::Harmless
            }
        };
        match member.effect {
            MemberEffect::Callable { name_slot, .. } => {
                if name_slot.map(usize::from) != Some(slot) {
                    Verdict::Harmless
                } else if definition.side == family.bucket {
                    used(DEFINES)
                } else if self.is_over_the_makers(family, definition) {
                    if self.passes_its_call_on(place) {
                        Verdict::Used(PASSES)
                    } else if self.program.edits_a_call_on_itself() {
                        Verdict::Used(ANSWERS)
                    } else {
                        Verdict::Harmless
                    }
                } else {
                    Verdict::Harmless
                }
            }
            MemberEffect::Forward {
                name_slot,
                prefix_slot,
            } => {
                let prefix = usize::from(prefix_slot);
                if slot == usize::from(name_slot) {
                    used(DEFINES)
                } else if slot == prefix + 1
                    && def::is_self_dispatch_keyword(Self::word(place.statement, place.index - 1))
                {
                    used(CALLS)
                } else if slot == prefix {
                    Verdict::Harmless
                } else {
                    Verdict::Text
                }
            }
            // `self deletemethod m` acts on a method that the class itself
            // declares, never on one that it gets.
            MemberEffect::Retraction
                if family.bucket == MethodBucket::Instance
                    && definition.side == MethodBucket::Class =>
            {
                Verdict::Harmless
            }
            MemberEffect::Retraction | MemberEffect::Visibility => used(DEFINES),
            _ if member.all_args_ref == Some(MemberRefKind::Method) => used(DEFINES),
            _ => Verdict::Harmless,
        }
    }

    // --- classes

    fn class_verdict(&self, class: &str, place: &Place<'_>) -> Verdict {
        if self.is_variable_reference(place) {
            return Verdict::Harmless;
        }
        let (start, path) = self.path_of(place);
        let is_whole_path = !self.is_qualifier(place);
        // `a::name` and `name::x` are parts of other names.
        let is_other_path = || {
            let own = path.trim_start_matches(':');
            let class = class.trim_start_matches(':');
            !class
                .strip_suffix(own)
                .is_some_and(|before| before.is_empty() || before.ends_with("::"))
        };
        if self.is_parameter_name(place)
            || (!is_whole_path || path.contains("::"))
                && is_other_path()
                && !self.file.document.source[..start as usize].ends_with(['}', ']', ')'])
                && !super::ordinary::is_imported_as(self.program, class, path)
            || path.starts_with("::")
                && path != class
                && is_whole_path
                && !self.file.document.source[..start as usize].ends_with(['}', ']', ')'])
                && !super::ordinary::is_imported_as(self.program, class, path)
        {
            return Verdict::Harmless;
        }
        let document = self.file.document;
        let word = Self::word(place.statement, place.index);
        let is_name = !word.contains(char::is_whitespace)
            && tcl_syntax::naming::key_tail(word) == self.program.target.name
            && !is_dynamic_word(word);
        if !is_name {
            // `method {export object} {…} {…}`
            let names_a_member = place
                .statement
                .definition
                .as_ref()
                .is_some_and(|definition| {
                    place.index == definition.at + 1
                        && definition.member.is_some_and(|member| {
                            matches!(member.effect, MemberEffect::Callable { .. })
                        })
                });
            return if names_a_member {
                Verdict::Harmless
            } else {
                self.text_verdict(place)
            };
        }
        match self.names_class(class, word, place.span.start()) {
            Some(false) => return Verdict::Harmless,
            Some(true) if place.index == 0 => return Verdict::Used(NAMES),
            _ if place.index == 0 => return Verdict::Used(CALLS),
            _ => {}
        }
        if let Some(definition) = &place.statement.definition {
            let names = definition
                .member
                .is_some_and(|member| member.all_args_ref == Some(MemberRefKind::Class))
                || definition.passes(&place.statement.command, place.index);
            return if names {
                Verdict::Used(NAMES)
            } else {
                Verdict::Harmless
            };
        }
        if place.index == 1 && self.calls_an_object(place.statement) {
            return Verdict::Harmless;
        }
        let verdict = self.text_verdict(place);
        let looks_up = || {
            let traits = Traits::REFLECTS_COMMAND_NAMES
                .union(Traits::INSTALLS_NAMED_DEFINITION)
                .union(Traits::IS_OO_METACLASS);
            let head = place.statement.command.name();
            let sub_word = Self::word(place.statement, 1);
            let args = arguments(place.statement);
            document.registry.get(head).is_some_and(|spec| {
                spec.traits.intersects(traits)
                    || spec.resolve_subcommand(sub_word).is_some_and(|sub| {
                        sub.traits.intersects(traits) || !sub.sub_subcommands.is_empty()
                    })
            }) || self.has_role(
                place.statement,
                place.index,
                &[ArgRole::CommandName, ArgRole::CommandNameProbe],
            ) || document.registry.lists_member_names(head, &args)
        };
        match verdict {
            Verdict::Harmless | Verdict::Text if looks_up() => Verdict::Used(NAMES),
            verdict => verdict,
        }
    }

    /// Whether `word` at `offset` finds the class, or another command. `None`
    /// when it finds none that the program defines.
    fn names_class(&self, class: &str, word: &str, offset: u32) -> Option<bool> {
        let analysis = self.file.document.analysis;
        self.file
            .command_named(word, offset, |name| {
                self.program.class(name).is_some() || analysis.all_procs.contains_key(name)
            })
            .map(|name| name == class)
    }

    // --- properties

    fn property_verdict(&self, classes: &[String], place: &Place<'_>) -> Verdict {
        let before = self.before(place);
        if let Some(definition) = &place.statement.definition {
            let concerns = definition
                .class_q
                .as_ref()
                .is_none_or(|class| self.program.is_related(class, classes));
            let declares = place.index == definition.at + 1
                && definition
                    .member
                    .is_some_and(|member| member.effect == MemberEffect::Configuration);
            return if concerns && declares {
                Verdict::Used(DEFINES)
            } else {
                Verdict::Harmless
            };
        }
        if !before.ends_with('-') {
            return Verdict::Harmless;
        }
        let word = Self::word(place.statement, place.index);
        if word.starts_with('<') {
            return Verdict::Used(NAMES);
        }
        let is_option = word.strip_prefix('-') == Some(self.program.target.name.as_str());
        if is_option && let Some((class, _)) = self.receiver(place.statement) {
            return if self.program.is_related(&class, classes) {
                Verdict::Used(NAMES)
            } else {
                Verdict::Harmless
            };
        }
        self.text_verdict(place)
    }

    // --- variables

    fn variable_verdict(&self, variable: &Variable, place: &Place<'_>) -> Verdict {
        let document = self.file.document;
        let offset = place.span.start();
        if self.is_qualifier(place) {
            return Verdict::Harmless;
        }
        let class_q = def::enclosing_class_at(document.analysis, offset)
            .map(str::to_owned)
            .or_else(|| self.owner_class(offset).map(|(class, _)| class));
        let concerns = if variable.of_object.is_empty() {
            class_q
                .as_ref()
                .is_some_and(|class| self.program.is_related(class, &variable.classes))
        } else {
            variable
                .of_object
                .iter()
                .any(|definition| contains(*definition, offset))
        };
        let before = self.before(place);
        let in_computed_namespace = before
            .strip_suffix("::")
            .is_some_and(|before| before.ends_with([']', '}']) || is_variable_path(before));
        if in_computed_namespace {
            return Verdict::Used(VARIABLE);
        }
        let token = place.statement.command.argv.get(place.index);
        let is_text = token.is_some_and(|token| token.kind == TokenType::Str);
        // A logged text, or a value that the calling code reads itself.
        if is_text && self.is_shown(place)
            || !concerns && !is_text && self.is_variable_reference(place)
        {
            return Verdict::Harmless;
        }
        if !concerns {
            return if self.is_argument_of_object(&variable.classes, offset)
                || self.links_the_objects_own(variable, place, class_q.as_deref())
                || self.names_one_in_an_unknown_namespace(place)
            {
                Verdict::Used(VARIABLE)
            } else {
                Verdict::Harmless
            };
        }
        if let Some(definition) = &place.statement.definition {
            let declares = definition.member.is_some_and(|member| member.all_args_var)
                && place.index > definition.at;
            return if declares && !self.is_another_cell(variable, place.span) {
                Verdict::Used(VARIABLE)
            } else {
                Verdict::Harmless
            };
        }
        let names_variable = self.is_variable_reference(place)
            || place.whole
                && self.has_role(
                    place.statement,
                    place.index,
                    &[
                        ArgRole::VarWrite,
                        ArgRole::VarRead,
                        ArgRole::VarCell,
                        ArgRole::LoopVarList,
                    ],
                );
        if names_variable {
            return if self.in_lambda(offset)
                || self.is_local(variable, class_q.as_deref(), place.span)
            {
                Verdict::Harmless
            } else {
                Verdict::Used(VARIABLE)
            };
        }
        let command = &place.statement.command;
        let introspects = document.registry.get(command.name()).is_some_and(|spec| {
            let sub = spec.resolve_subcommand(Self::word(place.statement, 1));
            sub.is_none_or(|sub| sub.sub_subcommands.is_empty())
                && sub
                    .map_or(spec.traits, |sub| sub.traits)
                    .contains(Traits::INTROSPECTS_BY_NAME)
        });
        let fixed = self.is_fixed_word(command.name(), &arguments(place.statement), place.index);
        if place.whole
            && !fixed
            && (introspects || self.has_role(place.statement, place.index, &[ArgRole::Pattern]))
        {
            return Verdict::Used(VARIABLE);
        }
        if place.whole && place.index <= 1 && self.calls_an_object(place.statement) {
            return Verdict::Harmless;
        }
        self.text_verdict(place)
    }

    /// Whether a method of the object's class links or declares the variable
    /// that `oo::objdefine` gives the object: `my variable v`.
    fn links_the_objects_own(
        &self,
        variable: &Variable,
        place: &Place<'_>,
        class_q: Option<&str>,
    ) -> bool {
        let Some(definition) = variable.of_object.first() else {
            return false;
        };
        let object = self.program.files.iter().find_map(|file| {
            let mut statements = file.statements.iter();
            let statement = statements
                .find(|statement| statement.command.span.start() == definition.start())?;
            let object = statement.command.texts.get(1)?;
            file.receiver_named(object, definition.start())
        });
        let may_be_its_class = object.is_none_or(|(class, _)| {
            class_q.is_none_or(|class_q| self.program.related(class_q, &class))
        });
        may_be_its_class
            && crate::instance_variables::words_naming(
                self.file.document,
                &self.program.target.name,
            )
            .iter()
            .any(|word| word.span == place.span && word.holder == variable.holder)
    }

    /// Whether the place names a variable in a namespace that can be the one of
    /// an object: `namespace eval [info object namespace $o] {variable v}`.
    fn names_one_in_an_unknown_namespace(&self, place: &Place<'_>) -> bool {
        let offset = place.span.start();
        self.links_from_a_computed_namespace(place)
            || (self.is_variable_reference(place)
                || place.whole
                    && self.has_role(
                        place.statement,
                        place.index,
                        &[ArgRole::VarWrite, ArgRole::VarRead, ArgRole::VarCell],
                    ))
                && self.is_in_an_unknown_namespace(offset)
    }

    /// Whether the word at `span` declares or links a variable of the same
    /// name that is not the renamed one.
    fn is_another_cell(&self, variable: &Variable, span: Span) -> bool {
        let name = &self.program.target.name;
        crate::instance_variables::words_naming(self.file.document, name)
            .iter()
            .any(|word| word.span == span && word.holder != variable.holder)
    }

    /// Whether `offset` stands in a lambda, which has variables of its own.
    pub(super) fn in_lambda(&self, offset: u32) -> bool {
        self.file
            .statements
            .iter()
            .filter(|statement| contains(statement.command.span, offset))
            .any(|statement| {
                let argv = &statement.command.argv;
                argv.iter()
                    .rposition(|token| token.span.start() <= offset)
                    .is_some_and(|index| {
                        argv[index].kind == TokenType::Str
                            && self.has_role(statement, index, &[ArgRole::LambdaLiteral])
                    })
            })
    }

    /// Whether the variable that `span` names is one of the method itself.
    fn is_local(&self, variable: &Variable, class_q: Option<&str>, span: Span) -> bool {
        let analysis = self.file.document.analysis;
        let name = &self.program.target.name;
        let Some(found) =
            def::lookup_var_in_scope_chain(&analysis.global_scope, span.start(), name, false)
        else {
            return false;
        };
        if self.file.is_parameter(found.definition_span) {
            return true;
        }
        if self.file.is_edited(found.definition_span) {
            return false;
        }
        let words = crate::instance_variables::words_naming(self.file.document, name);
        if let Some(word) = words.iter().find(|word| word.span == found.definition_span) {
            return word.holder != variable.holder;
        }
        let declared = class_q
            .and_then(|class| self.program.class(class))
            .is_some_and(|class| class.variables.contains(name));
        !declared
            && self
                .file
                .methods()
                .any(|method| contains(method.body_span, found.definition_span.start()))
    }

    /// Whether `offset` stands in a word that a call hands to an object of
    /// `classes` (`$o eval {puts $v}`).
    fn is_argument_of_object(&self, classes: &[String], offset: u32) -> bool {
        self.file
            .statements
            .iter()
            .filter(|statement| contains(statement.command.span, offset))
            .filter(|statement| {
                statement
                    .command
                    .argv
                    .get(2)
                    .is_some_and(|token| token.span.start() <= offset)
            })
            // The body of a new class is no code for the metaclass.
            .filter(|statement| {
                let spec = self.file.document.registry.get(statement.command.name());
                !spec.is_some_and(|spec| spec.traits.contains(Traits::IS_OO_METACLASS))
            })
            .filter_map(|statement| self.receiver(statement))
            .any(|(class, _)| self.program.is_related(&class, classes))
    }
}

/// Whether `before` ends in a variable (`$ns`).
fn is_variable_path(before: &str) -> bool {
    before
        .trim_end_matches(|c: char| c.is_alphanumeric() || matches!(c, '_' | ':'))
        .ends_with('$')
}

pub(super) fn is_object_word(kind: TokenType) -> bool {
    matches!(kind, TokenType::Var | TokenType::Cmd)
}

pub(super) fn arguments(statement: &Statement) -> Vec<&str> {
    statement
        .command
        .texts
        .iter()
        .skip(1)
        .map(String::as_str)
        .collect()
}
