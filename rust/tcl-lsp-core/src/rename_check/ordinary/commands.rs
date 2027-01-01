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

//! Procedures and namespaces: names that are taken, and places that keep the
//! old name.

use super::{ENSEMBLE, PathEnd, holder, traits_of};
use crate::definition::enclosing_class_at;
use crate::member_sites::contains;
use crate::rename_check::Finding;
use crate::rename_check::leftovers::{NAMES, Place, RUN, Scan, Verdict, is_object_word};
use crate::rename_check::new_name::{Taken, in_files};
use crate::rename_check::program::{Definition, Kind, Program, Statement};
use tcl_compiler::analyser::program_objects::is_in_this_document;
use tcl_compiler::naming::is_dynamic_word;
use tcl_lexer::Span;
use tcl_registry::definer::MemberEffect;
use tcl_registry::{ArgRole, Traits};
use tcl_syntax::naming::{key_tail, qualify};

const EXPECTED: &str = "the program compares the error message or the result with this text";

const ANOTHER: &str = "another command with this name is defined here";

const OTHER_COMMAND: &str = "this call finds another command with the same name";

const USAGE: &str = "wrong # args: should be ";

/// A command that a call finds instead of the renamed procedure, or a call that
/// finds the renamed procedure instead of its own command.
pub(in crate::rename_check) fn command_in_the_way(
    program: &Program<'_>,
    command: &str,
    new_name: &str,
) -> Option<Taken> {
    let renamed = format!("{}{new_name}", command.strip_suffix(key_tail(command))?);
    let exists = |name: &str| defines(program, name);
    let imported: Vec<String> = importing_namespaces(program, command)
        .into_iter()
        .map(|namespace| qualify(&namespace, new_name))
        .collect();
    if exists(&renamed) || imported.iter().any(|name| exists(name)) {
        return Some((0, None, "a command".to_owned()));
    }
    let is_ours = |name: &str| name == renamed || imported.iter().any(|known| known == name);
    let known = |name: &str| is_ours(name) || exists(name);
    in_files(program, |file| {
        let source = file.document.source;
        let edited = file.edits.iter().copied().find(|edit| {
            path_before(source, *edit, command).is_some_and(|path| {
                file.command_named(&format!("{path}{new_name}"), edit.start(), known)
                    .is_some_and(|found| !is_ours(&found))
            })
        });
        edited.or_else(|| {
            file.statements.iter().find_map(|statement| {
                let word = statement.command.name();
                let head = statement.command.argv.first()?.span;
                (statement.definition.is_none()
                    && key_tail(word) == new_name
                    && !is_dynamic_word(word)
                    && file
                        .command_named(word, head.start(), known)
                        .is_some_and(|found| is_ours(&found)))
                .then_some(head)
            })
        })
    })
    .map(|(file, span)| (file, Some(span), "a command that is called here".to_owned()))
}

/// Whether the program has a command `name` that isn't the language's.
pub(super) fn defines(program: &Program<'_>, name: &str) -> bool {
    program.files.iter().any(|file| {
        let analysis = file.document.analysis;
        let class = analysis.all_classes.get(name);
        analysis.all_procs.contains_key(name)
            || analysis.renamed_commands.contains_key(name)
            || analysis.command_aliases.contains_key(name)
            || class.is_some_and(|class| is_in_this_document(class.name_span))
    })
}

/// The namespace in front of an edited name of `command`: `a::` of `a::name`.
fn path_before<'a>(source: &'a str, edit: Span, command: &str) -> Option<&'a str> {
    let is_part = |c: char| c.is_alphanumeric() || matches!(c, '_' | ':');
    let before = source[..edit.start() as usize].trim_end_matches(is_part);
    source[before.len()..edit.end() as usize].strip_suffix(key_tail(command))
}

/// An edited call that finds another command first, as with the `namespace
/// path` of another file.
pub(in crate::rename_check) fn edits_a_call_of_another(program: &Program<'_>) -> Option<Finding> {
    let Kind::Procedure(command) = &program.target.kind else {
        return None;
    };
    in_files(program, |file| {
        let scan = Scan { program, file };
        file.edits.iter().copied().find(|edit| {
            let is_defined = file.procedures().any(|known| known.name_span == *edit);
            let Some(path) = path_before(file.document.source, *edit, command) else {
                return false;
            };
            let word = format!("{path}{}", key_tail(command));
            let is_call = file.statement_at(edit.start()).is_some_and(|found| {
                let (statement, index) = found;
                statement.command.texts.get(index) == Some(&word)
            });
            if is_defined || !is_call {
                return false;
            }
            let exists = |name: &str| name == command || defines(program, name);
            let found = file.command_named(&word, edit.start(), exists);
            found.is_some_and(|found| defines(program, &found) && found != *command)
                && !scan.names_command(command, &word, edit.start())
        })
    })
    .map(|(file, span)| Finding {
        file,
        span: Some(span),
        reason: OTHER_COMMAND.to_owned(),
    })
}

/// An edited definition of another procedure with the same last word, as
/// `proc a::name` is for `name`, a definition of the procedure that is not
/// edited, or an ensemble that has the procedure's name.
pub(in crate::rename_check) fn edits_another_definition(program: &Program<'_>) -> Option<Finding> {
    let Kind::Procedure(command) = &program.target.kind else {
        return None;
    };
    in_files(program, |file| {
        let analysis = file.document.analysis;
        let another = file.procedures().find_map(|procedure| {
            let is_ours = procedure.qualified_name == *command;
            // After `rename name other`, a second definition is another command,
            // and a file without any edit belongs to another program.
            let is_same = !file.edits.is_empty()
                && file.text(procedure.name_span).ends_with(key_tail(command))
                && !analysis.retired_commands.contains_key(command);
            let is_edited = file.is_edited(procedure.name_span);
            // A method defines it in the namespace of its object, where the other
            // methods find it.
            let written = file.text(procedure.name_span);
            let is_an_objects = key_tail(written) == key_tail(command)
                && !written.starts_with("::")
                && file.document.in_member_body(procedure.name_span.start());
            (is_an_objects || is_ours && is_same && !is_edited || !is_ours && is_edited)
                .then_some(procedure.name_span)
        });
        another.or_else(|| {
            let mut ensembles = analysis.ensembles.iter();
            ensembles
                .find(|record| record.ensemble == *command)
                .map(|record| Span::new(record.at, record.at + 1))
        })
    })
    .map(|(file, span)| Finding {
        file,
        span: Some(span),
        reason: ANOTHER.to_owned(),
    })
}

/// Whether `path` is the command's name in a namespace that imports it.
pub(in crate::rename_check) fn is_imported_as(
    program: &Program<'_>,
    command: &str,
    path: &str,
) -> bool {
    // `b::name` can mean `::a::b::name`.
    let is_relative = path.contains("::") && !path.starts_with("::");
    let relative = is_relative.then(|| format!("::{}", holder(path)));
    key_tail(path) == key_tail(command)
        && importing_namespaces(program, command)
            .iter()
            .any(|namespace| match &relative {
                Some(end) => namespace.ends_with(end.as_str()),
                None => namespace == holder(path),
            })
}

/// The namespaces that import `command`.
pub(super) fn importing_namespaces(program: &Program<'_>, command: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for import in program
        .files
        .iter()
        .flat_map(|file| &file.document.analysis.namespace_imports)
    {
        let pattern = qualify("::", &import.pattern);
        let matches = holder(&pattern) == holder(command)
            && tcl_syntax::glob::string_match(key_tail(&pattern), key_tail(command));
        let namespace = qualify("::", &import.ns);
        if matches && !found.contains(&namespace) {
            found.push(namespace);
        }
    }
    found
}

impl Scan<'_, '_> {
    pub(in crate::rename_check) fn procedure_verdict(
        &self,
        command: &str,
        place: &Place<'_>,
    ) -> Verdict {
        let (start, path) = self.path_of(place);
        let source = self.file.document.source;
        if self.is_variable_reference(place) || source[..start as usize].ends_with(['$', '-']) {
            return Verdict::Harmless;
        }
        if source[place.span.end() as usize..].starts_with("::")
            || self.has_role(place.statement, place.index, &[ArgRole::NamespaceName])
        {
            return Verdict::Harmless;
        }
        if self.follows_a_computed_part(place) {
            return Verdict::Used(NAMES);
        }
        let head = self.ensemble_before(command, place);
        let ensemble = head.is_some();
        let start = head.unwrap_or(start);
        let elsewhere = !ensemble && self.finds_elsewhere(place.span.start(), path);
        let names = ensemble || elsewhere || self.names_command(command, path, place.span.start());
        if Self::is_definition_word(place) {
            return Verdict::Harmless;
        }
        if !names {
            return if self.is_a_text_for_elsewhere(place) {
                Verdict::Text
            } else {
                self.verdict_on_the_end_of_a_path(place)
            };
        }
        if elsewhere
            && self.has_role(place.statement, place.index, &[ArgRole::Name])
            && !self.is_in_a_child(place.span.start())
        {
            return Verdict::Used(NAMES);
        }
        if !ensemble && !elsewhere && self.is_another_command(command, place, path) {
            return self.verdict_on_the_end_of_a_path(place);
        }
        if self.is_parameter_name(place) || self.is_a_map_key(place) {
            return Verdict::Harmless;
        }
        let word = Self::word(place.statement, place.index);
        let is_word = word == path;
        if place.index == 0 {
            return if is_word {
                Verdict::Used(NAMES)
            } else if Self::is_script(place) && self.can_start_a_command(start) {
                Verdict::Used(RUN)
            } else {
                Verdict::Harmless
            };
        }
        if ensemble && place.whole {
            return Verdict::Used(ENSEMBLE);
        }
        let passes =
            |definition: &Definition| definition.passes(&place.statement.command, place.index);
        if is_word && place.statement.definition.as_ref().is_some_and(passes) {
            return Verdict::Used(NAMES);
        }
        if self.is_case_pattern(place) {
            return self.case_verdict(place);
        }
        let is_default = self.has_role(place.statement, place.index, &[ArgRole::ParamList]);
        if !is_word && !is_default && !self.can_start_a_command(start) {
            return if self.is_expected(place) {
                Verdict::Used(EXPECTED)
            } else if !self.runs(place.statement, place.index) {
                self.list_verdict(place)
            } else if self.is_shown_by_the_text(start) {
                self.case_verdict(place)
            } else {
                Verdict::Used(RUN)
            };
        }
        if is_word && self.looks_up_commands(place) {
            return Verdict::Used(NAMES);
        }
        if self.is_expected(place) {
            return Verdict::Used(EXPECTED);
        }
        self.text_that_runs(place, start)
    }

    /// The verdict on a name behind the first word of a text: `{other name}`
    /// can be a list of names.
    fn list_verdict(&self, place: &Place<'_>) -> Verdict {
        match self.text_verdict(place) {
            Verdict::Text => Verdict::Text,
            _ => self.case_verdict(place),
        }
    }

    /// Whether the place stands in a text that the program compares with an
    /// error message or a result of the renamed procedure.
    fn is_expected(&self, place: &Place<'_>) -> bool {
        let statement = place.statement;
        let shown = || matches!(self.text_verdict(place), Verdict::Harmless);
        // The usage message that Tcl makes from the name of a procedure.
        let is_usage = self.file.document.source[..self.path_of(place).0 as usize]
            .strip_suffix('"')
            .is_some_and(|before| before.trim_end_matches('\\').ends_with(USAGE));
        if is_usage {
            return !shown();
        }
        let spec = self.file.document.registry.get(statement.command.name());
        let Some(expected) = spec.and_then(|spec| spec.expected_completion.as_ref()) else {
            return false;
        };
        // Behind the quotation mark that message names another procedure.
        let is_other_usage = Self::word(statement, place.index).contains(USAGE);
        let calls_it = || {
            let span = statement.command.span;
            let mut edits = self.file.edits.iter();
            edits.any(|edit| contains(span, edit.start()))
        };
        let texts = &statement.command.texts;
        // The first two words are the test's name and its description.
        place.index > 2
            && !self.runs(statement, place.index)
            && !is_other_usage
            && !self.is_shown(place)
            && (self.is_element(place) || self.in_a_pattern(place))
            && (calls_it() || texts.iter().any(|word| word == expected.codes_option))
    }

    /// Whether `path` at `offset` finds the renamed command, by its own name
    /// or by an import.
    pub(super) fn names_command(&self, command: &str, path: &str, offset: u32) -> bool {
        if !path.contains("::")
            && let Some(owner) = self.class_of_the_procedure()
            && enclosing_class_at(self.file.document.analysis, offset) != Some(owner)
        {
            return false;
        }
        let imported: Vec<String> = importing_namespaces(self.program, command)
            .into_iter()
            .map(|namespace| qualify(&namespace, key_tail(command)))
            .collect();
        let is_ours = |name: &str| name == command || imported.iter().any(|known| known == name);
        self.file
            .command_named(path, offset, |name| {
                is_ours(name)
                    || self
                        .program
                        .files
                        .iter()
                        .any(|file| file.document.analysis.all_procs.contains_key(name))
            })
            .is_some_and(|name| is_ours(&name))
    }

    /// The class whose body defines the renamed procedure, as `snit::type` can.
    fn class_of_the_procedure(&self) -> Option<&str> {
        self.program.files.iter().find_map(|file| {
            file.statements.iter().find_map(|statement| {
                let definition = statement.definition.as_ref()?;
                let class = definition.class_q.as_deref()?;
                let name = statement.command.argv.get(definition.at + 1)?;
                file.edits
                    .iter()
                    .any(|edit| contains(name.span, edit.start()))
                    .then_some(class)
            })
        })
    }

    /// Whether the place stands in a definition of a class that uses no
    /// command there.
    fn is_definition_word(place: &Place<'_>) -> bool {
        use tcl_registry::definer::MemberEffect;
        place
            .statement
            .definition
            .as_ref()
            .is_some_and(|definition| {
                !definition.passes(&place.statement.command, place.index)
                    && !definition.member.is_some_and(|member| {
                        matches!(member.effect, MemberEffect::Forward { prefix_slot, .. }
                    if place.index == definition.at + 1 + usize::from(prefix_slot))
                    })
            })
    }

    pub(super) fn looks_up_commands(&self, place: &Place<'_>) -> bool {
        traits_of(self.file, place.statement).contains(Traits::REFLECTS_COMMAND_NAMES)
            || self.has_role(
                place.statement,
                place.index,
                &[
                    ArgRole::CommandName,
                    ArgRole::CommandNameProbe,
                    ArgRole::CommandPrefix,
                ],
            )
    }

    pub(in crate::rename_check) fn namespace_verdict(
        &self,
        namespace: &str,
        place: &Place<'_>,
    ) -> Verdict {
        let (start, path) = self.path_of(place);
        let source = self.file.document.source;
        if self.follows_a_computed_part(place) {
            return Verdict::Used(NAMES);
        }
        let here = self.namespace_at(place.span.start());
        if qualify(&here, path) != namespace
            && qualify("::", path) != namespace
            && !self.finds_elsewhere(place.span.start(), path)
        {
            return Verdict::Harmless;
        }
        if source[place.span.end() as usize..].starts_with("::") {
            let before = &source[..start as usize];
            let is_reference = before.ends_with('$') || before.ends_with("${");
            let defines = self.has_role(place.statement, place.index, &[ArgRole::Name]);
            let is_text = || !matches!(self.text_verdict(place), Verdict::Harmless);
            return if is_reference || defines || is_text() {
                Verdict::Used(NAMES)
            } else {
                self.names_variable(place)
            };
        }
        if self.is_variable_reference(place) || source[..start as usize].ends_with(['$', '-']) {
            return Verdict::Harmless;
        }
        let is_word = Self::word(place.statement, place.index) == path;
        let is_ensemble = self
            .program
            .files
            .iter()
            .flat_map(|file| &file.document.analysis.ensembles)
            .any(|record| record.ensemble == namespace);
        if is_ensemble && (is_word || self.can_start_a_command(start)) {
            return if place.index == 0 {
                Verdict::Used(NAMES)
            } else {
                self.text_that_runs(place, start)
            };
        }
        if is_word && place.index > 0 {
            return self.text_verdict(place);
        }
        self.list_verdict(place)
    }

    /// Whether the place is a name in a parameter list, and not a default
    /// value: `{name {other name}}`.
    pub(in crate::rename_check) fn is_parameter_name(&self, place: &Place<'_>) -> bool {
        let in_definition = || {
            let definition = place.statement.definition.as_ref()?;
            let MemberEffect::Callable { params_slot, .. } = definition.member?.effect else {
                return None;
            };
            Some(definition.at + 1 + usize::from(params_slot?))
        };
        if in_definition() != Some(place.index)
            && !self.has_role(place.statement, place.index, &[ArgRole::ParamList])
        {
            return false;
        }
        let list = place.statement.command.argv[place.index].span.start() as usize;
        let before = &self.file.document.source[list..place.span.start() as usize];
        let mut open = Vec::new();
        for (at, c) in before.char_indices() {
            match c {
                '{' => open.push(at),
                '}' => drop(open.pop()),
                _ => {}
            }
        }
        match open[..] {
            [] | [_] => true,
            [_, element] => before[element + 1..].trim().is_empty(),
            _ => false,
        }
    }

    /// Whether the command before `start` in a text of code only shows its
    /// words: `"puts name"`.
    fn is_shown_by_the_text(&self, start: u32) -> bool {
        let before = &self.file.document.source[..start as usize];
        let command = before.rsplit([';', '\n', '[', '{', '"']).next();
        let head = command.and_then(|command| command.split_whitespace().next());
        head.is_some_and(|head| self.file.document.registry.only_shows_text(head))
    }

    /// The verdict on a text with a command in it.
    fn text_that_runs(&self, place: &Place<'_>, start: u32) -> Verdict {
        // A default value in a parameter list reaches the body as a value.
        if self.has_role(place.statement, place.index, &[ArgRole::ParamList]) {
            return Verdict::Text;
        }
        let substitutes =
            traits_of(self.file, place.statement).contains(Traits::PERFORMS_SUBSTITUTION);
        match self.text_verdict(place) {
            Verdict::Used(_) if substitutes && !self.can_start_a_command(start) => Verdict::Text,
            verdict => verdict,
        }
    }

    /// The words of `statement` whose computed value is the name of a command.
    pub(in crate::rename_check) fn command_uses(
        &self,
        statement: &Statement,
        computed: &impl Fn(&usize) -> bool,
    ) -> Vec<usize> {
        let calls = is_object_word(statement.command.argv[0].kind)
            && self.receiver(statement).is_none()
            || self.path_end(statement, 0) == Some(PathEnd::Value);
        let roles = [ArgRole::CommandName, ArgRole::CommandNameProbe];
        // `rename $name other`
        let reflects = traits_of(self.file, statement).contains(Traits::REFLECTS_COMMAND_NAMES);
        let names = (1..statement.command.argv.len())
            .filter(computed)
            .filter(|index| reflects || self.can_have_role(statement, *index, &roles));
        calls.then_some(0).into_iter().chain(names).collect()
    }

    /// The words of `statement` whose computed value names a namespace, or
    /// something in one.
    pub(in crate::rename_check) fn namespace_uses(
        &self,
        statement: &Statement,
        computed: &impl Fn(&usize) -> bool,
    ) -> Vec<usize> {
        let mut uses = self.command_uses(statement, computed);
        uses.extend(
            (0..statement.command.argv.len())
                .filter(computed)
                .filter(|index| {
                    Self::word(statement, *index).contains("::")
                        || self.has_role(statement, *index, &[ArgRole::NamespaceName])
                }),
        );
        uses
    }
}
