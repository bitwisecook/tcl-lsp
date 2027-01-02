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

//! The last check of a rename, over the finished edits of all files.
//!
//! The rename itself collects the places that name a class, a method, a
//! property or an instance variable. This check looks at the program that the
//! edits leave behind and refuses the rename if
//!
//! * the new name is taken,
//! * the new name's first letter hides a method from its callers or shows it
//!   to them,
//! * the old name stands somewhere that no edit changes and that can run it
//!   or use it as a name ([`leftovers`]).
//!
//! A comment and a text that is only printed can keep the old name. A name
//! that the program builds at run time (`"wo$x"`) is not found.

mod callers;
mod flow;
mod glued;
mod indirect;
mod leftovers;
mod measured;
mod moved;
mod new_name;
mod ordinary;
mod program;
mod removed;
mod sources;
mod unseen;

use tcl_compiler::analyser::AnalysisResult;
use tcl_lexer::{LineIndex, Span};

use crate::definition::{LspRange, byte_offset_at};
use crate::rename_safety::RenameRefusal;
use flow::LazyFlow;
use program::{Kind, Program};

/// One file of the program and what the rename changes in it.
pub struct RenamedDocument<'a> {
    /// Its address; the last part names the file in a message.
    pub uri: &'a str,
    /// Its text before the rename.
    pub source: &'a str,
    /// The dialect it is read in.
    pub dialect: &'static tcl_dialect::DialectProfile,
    /// An analysis that also knows the classes of the other files.
    pub analysis: &'a AnalysisResult,
    /// The places that the rename rewrites. Empty in a file that it leaves
    /// alone.
    pub edits: Vec<LspRange>,
}

/// Whether a file can depend on the rename although it holds neither name: it
/// has a pattern such as `::box::c*` that matches only one of the two.
#[must_use]
pub fn has_a_pattern_for_one(source: &str, old_name: &str, new_name: &str) -> bool {
    source
        .split(|c: char| c.is_whitespace() || matches!(c, '{' | '}' | '"' | ';' | ']'))
        .filter(|word| word.contains(['*', '?']))
        .any(|word| {
            let pattern = tcl_syntax::naming::key_tail(word);
            tcl_syntax::glob::string_match(pattern, old_name)
                != tcl_syntax::glob::string_match(pattern, new_name)
        })
}

/// Whether a file can call the procedure `name` although it doesn't hold the
/// name: it has a word such as `cmd_$c` whose written start or end fits. It
/// reads the text alone, so it also says yes to words that are no call.
#[must_use]
pub fn has_a_built_name(source: &str, name: &str) -> bool {
    let is_end = |c: char| c.is_whitespace() || ";\"{}[]$".contains(c);
    let fits_before = |at: usize| {
        let front = source[..at].rsplit(is_end).next().unwrap_or_default();
        let front = tcl_syntax::naming::key_tail(front);
        !front.is_empty() && name.starts_with(front)
    };
    let fits_after = |at: usize| {
        let back = source[at..].split(is_end).next().unwrap_or_default();
        !back.is_empty() && name.ends_with(back)
    };
    source
        .match_indices(['$', '[', ']', '}'])
        .any(|(at, found)| match found {
            "$" => {
                let after = &source[at + 1..];
                let rest = after.trim_start_matches(|c: char| c.is_alphanumeric() || c == '_');
                let rest = match rest.split_once(')') {
                    Some((key, rest)) if key.starts_with('(') => rest,
                    _ => rest,
                };
                fits_before(at) || fits_after(source.len() - rest.len())
            }
            "[" => fits_before(at),
            _ => fits_after(at + 1),
        })
}

/// What a rename changes the name of.
pub struct Renamed {
    /// The old name.
    pub name: String,
    /// A file with one of these words in it uses the class, wherever it is.
    pub named_by: Vec<String>,
    /// The qualified names of the classes of classes whose method it is. The
    /// classes that those below them make have the method too.
    pub makers: Vec<String>,
    /// Another set of callers can find the method under the new name, so a file
    /// that lists the methods sees the change too.
    pub changes_export: bool,
    /// The qualified name of the procedure.
    pub command: Option<String>,
    /// Whether it is a class.
    pub is_class: bool,
}

/// What the edits of `documents` rename, if it is a class, a method, a
/// property, an instance variable or a procedure.
#[must_use]
pub fn renamed(documents: &[RenamedDocument<'_>], new_name: &str) -> Option<Renamed> {
    let (target, makers) = Program::renamed(documents)?;
    let named_by = target.kind.named_by();
    let changes_export = matches!(target.kind, Kind::Method(_))
        && starts_small(&target.name) != starts_small(new_name);
    let is_class = matches!(target.kind, Kind::Class(_));
    let command = match target.kind {
        Kind::Procedure(command) => Some(command),
        _ => None,
    };
    Some(Renamed {
        name: target.name,
        command,
        named_by,
        makers,
        changes_export,
        is_class,
    })
}

/// Whether `text` has `name` as a word of its own.
#[must_use]
pub fn has_word(text: &str, name: &str) -> bool {
    word_places(text, name).next().is_some()
}

/// Whether Tcl exports a method of this name unless told otherwise.
fn starts_small(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase())
}

/// Where `text` has `name` as a word of its own.
pub fn word_places<'a>(text: &'a str, name: &'a str) -> impl Iterator<Item = usize> + 'a {
    let is_part = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(name)
        .map(|(at, _)| at)
        .filter(move |at| {
            !text[..*at].ends_with(is_part) && !text[at + name.len()..].starts_with(is_part)
        })
}

/// Whether a rename can start at the position: one of `edits` changes the word
/// there, or it is a word of a command that the registry does not know, such as
/// the subcommand of an ensemble that maps it to another name. Any other word
/// only looks like the name of something.
#[must_use]
pub fn starts_at(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    edits: &[LspRange],
    (line, character): (u32, u32),
) -> bool {
    let index = LineIndex::new(source);
    let offset = |line, character| byte_offset_at(&index, source, line, character) as usize;
    let at = offset(line, character);
    let ends = |c: char| c.is_whitespace() || "[]{}()\";$,".contains(c);
    let from = source[..at]
        .char_indices()
        .rfind(|(_, c)| ends(*c))
        .map_or(0, |(at, c)| at + c.len_utf8());
    let to = source[at..].find(ends).map_or(source.len(), |end| at + end);
    edits.iter().any(|edit| {
        offset(edit.start_line, edit.start_character) <= to
            && from <= offset(edit.end_line, edit.end_character)
    }) || {
        let registry = crate::registry_for_dialect_profile(dialect);
        crate::cursor_command::command_at(source, at, registry, dialect)
            .is_some_and(|command| registry.get(&command.head).is_none())
    }
}

type Step<'c> = &'c dyn Fn(&Program<'_>) -> Option<Finding>;

/// Why the rename that writes `new_name` over the edited places of
/// `documents` would change what the program does. The first document is the
/// one the request came from: only a place in it becomes the refusal's range.
/// `None` for a rename of something else, such as a procedure.
#[must_use]
pub fn refusal(documents: &[RenamedDocument<'_>], new_name: &str) -> Option<RenameRefusal> {
    refusal_while(documents, new_name, &|| true)
}

/// The same check, which ends early once `goes_on` says no. What it answers
/// then means nothing.
#[must_use]
pub fn refusal_while(
    documents: &[RenamedDocument<'_>],
    new_name: &str,
    goes_on: &dyn Fn() -> bool,
) -> Option<RenameRefusal> {
    let program = Program::of(documents, goes_on)?;
    let flow = LazyFlow::of(&program);
    let steps: [Step<'_>; 34] = [
        &|program| new_name::taken(program, new_name),
        &|program| new_name::changes_export(program, new_name),
        &ordinary::edits_another_name,
        &ordinary::edits_another_definition,
        &ordinary::edits_a_call_of_another,
        &ordinary::is_the_global_one,
        &ordinary::edits_in_an_unknown_frame,
        &ordinary::edits_in_another_interpreter,
        &ordinary::edits_in_an_unknown_namespace,
        &ordinary::edits_a_name_of_its_own,
        &ordinary::edits_an_uncertain_path,
        &ordinary::runs_at_another_time,
        &ordinary::edits_a_call_of_an_ensemble,
        &ordinary::is_listed_beside_a_map,
        &|program| ordinary::pattern_loses_it(program, new_name),
        &callers::handles_a_channel,
        &callers::written_with_a_backslash,
        &leftovers::edits_the_other_side,
        &|_| leftovers::find(&flow),
        &moved::find,
        &|_| leftovers::uncertain_edit(&flow),
        &|_| ordinary::compared_pattern_loses_it(&flow, new_name),
        &|_| measured::find(&flow, new_name),
        &|_| glued::find(&flow, new_name),
        &|_| callers::reached_by_a_value(&flow),
        &|_| callers::shortened_for_an_ensemble(&flow),
        &indirect::through_a_moved_ensemble,
        &indirect::behind_an_empty_value,
        &indirect::for_a_channel_made_elsewhere,
        &|program| indirect::listed_by_a_pattern(program, new_name),
        &indirect::joined_from_parts,
        &indirect::called_by_a_built_name,
        &|_| indirect::begins_with_a_value(&flow),
        &|_| indirect::called_by_a_method_name(&flow),
    ];
    let finding = steps
        .into_iter()
        .take_while(|_| program.goes_on())
        .find_map(|step| step(&program));
    if program.is_too_large.get() {
        return Some(RenameRefusal {
            reason: too_many_uses(new_name),
            range: None,
        });
    }
    Some(finding?.refusal(&program, new_name))
}

/// Why a rename is refused whose check would take too long or too much memory.
#[must_use]
pub fn too_many_uses(new_name: &str) -> String {
    format!(
        "cannot rename this name to `{new_name}`: it is used in too many places to check the \
         rename. Rename it by hand."
    )
}

/// Why a rename at a place that it finds nothing to change for is refused: the
/// program deletes or renames the method there itself.
#[must_use]
pub fn removed_method(
    document: &RenamedDocument<'_>,
    position: (u32, u32),
    new_name: &str,
) -> Option<RenameRefusal> {
    let (name, finding) = removed::find(document, position)?;
    Some(finding.refusal_in(document.uri, document.source, &name, new_name))
}

/// A place that forbids the rename.
struct Finding {
    /// The index of the file.
    file: usize,
    span: Option<Span>,
    reason: String,
}

impl Finding {
    fn refusal(self, program: &Program<'_>, new_name: &str) -> RenameRefusal {
        let file = &program.files[self.file];
        self.refusal_in(
            file.uri,
            file.document.source,
            &program.target.name,
            new_name,
        )
    }

    fn refusal_in(self, uri: &str, source: &str, name: &str, new_name: &str) -> RenameRefusal {
        RenameRefusal::at(
            format!("cannot rename `{name}` to `{new_name}`: {}.", self.reason),
            source,
            &LineIndex::new(source),
            self.span,
        )
        .placed_in(uri)
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use super::*;
    use tcl_compiler::analyser::Analyser;

    fn checked(names: usize, goes_on: &dyn Fn() -> bool) -> Option<RenameRefusal> {
        let mut source = "proc make {} {}\nset v1 1\nset v2 1\nset v3 1\nset v4 1\n".to_owned();
        for at in 0..names {
            writeln!(
                source,
                "set at{at} [lindex {{v1 v2 v3 v4}} 1]\nset $at{at} make"
            )
            .unwrap();
        }
        checked_in(&source, goes_on)
    }

    fn checked_in(source: &str, goes_on: &dyn Fn() -> bool) -> Option<RenameRefusal> {
        let analysis = Analyser::new().analyse(source, "tcl9.0").clone();
        let document = RenamedDocument {
            uri: "file:///main.tcl",
            source,
            dialect: tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            analysis: &analysis,
            edits: vec![LspRange {
                start_line: 0,
                start_character: 5,
                end_line: 0,
                end_character: 9,
            }],
        };
        refusal_while(&[document], "fresh", goes_on)
    }

    #[test]
    fn a_check_that_grows_too_large_refuses_the_rename() {
        assert!(checked(100, &|| true).is_none());
        let refusal = checked(1000, &|| true).expect("a refusal");
        assert_eq!(refusal.reason, too_many_uses("fresh"));
    }

    #[test]
    fn a_check_ends_when_nobody_waits_for_it() {
        let asked = std::cell::Cell::new(0);
        let goes_on = || {
            asked.set(asked.get() + 1);
            asked.get() < 4
        };
        assert!(checked(1000, &goes_on).is_none());
        assert!(asked.get() < 20, "{}", asked.get());
    }

    #[test]
    fn a_text_tells_that_it_can_build_a_name() {
        for text in [
            "cmd_$c",
            "return [::n::cmd_[string tolower $c] 1]",
            "eval \"cmd_$c 1\"",
            "${n}_work 1",
            "$n-work",
            "$n(a b)rk",
            "[first $n]work",
        ] {
            assert!(has_a_built_name(text, "cmd_work") || has_a_built_name(text, "cmd-work"));
        }
        for text in [
            "$c",
            "act_$c",
            "cmd_${n}::$c",
            "[list cmd $c]",
            "if {$a} {b}",
        ] {
            assert!(!has_a_built_name(text, "help_work"), "{text}");
        }
    }

    #[test]
    fn a_check_ends_wherever_it_is_stopped() {
        let stopped_after = |most: usize| {
            let asked = std::cell::Cell::new(0);
            let refusal = checked(100, &|| {
                asked.set(asked.get() + 1);
                asked.get() < most
            });
            assert!(refusal.is_none());
            asked.get()
        };
        let all = stopped_after(usize::MAX);
        for most in (1..all).step_by(all / 60) {
            let asked = stopped_after(most);
            assert!(asked < most + 60, "{most} {asked}");
        }
    }

    #[test]
    fn a_check_asks_at_each_statement_of_a_program() {
        let asked = |plain: usize| {
            let asked = std::cell::Cell::new(0);
            let source = "proc make {} {}\nset at [lindex {v1 v2} 1]\nset $at make\n".to_owned()
                + &"puts plain\n".repeat(plain);
            let _ = checked_in(&source, &|| {
                asked.set(asked.get() + 1);
                true
            });
            asked.get()
        };
        // Four loops read all statements to see where a text can go.
        let (few, many) = (asked(100), asked(200));
        assert!(many >= few + 400, "{few} {many}");
    }

    #[test]
    fn a_check_asks_at_each_place_of_a_common_word() {
        let asked = |places: usize| {
            let asked = std::cell::Cell::new(0);
            let source = "proc make {} {}\n".to_owned() + &"puts {make it}\n".repeat(places);
            let _ = checked_in(&source, &|| {
                asked.set(asked.get() + 1);
                true
            });
            asked.get()
        };
        assert!(asked(200) >= asked(100) + 100);
    }
}
