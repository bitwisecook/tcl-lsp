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

//! Definitions a literal loop names (#2994).
//!
//! `foreach n {p1 p2} {proc $n {} {…}}` declares `::p1` and `::p2`, and
//! `foreach c {A B} {oo::define $c {…}}` extends two classes, through a word
//! that is a variable read.  A rename must rewrite the *list element* that
//! carries the name: the definition word itself is `$n`, shared by every
//! element, and rewriting it would break them all.

use tcl_compiler::analyser::AnalysisResult;
use tcl_compiler::segmenter::{SegmentedCommand, segment_commands_with_offset_and_config};
use tcl_lexer::{Lexer, LexerConfig, LineIndex, Span, Token, TokenType};
use tcl_registry::hooks::AnalyserHookId;
use tcl_registry::{ArgRole, CommandRegistry, Traits};

use crate::definition::{LspRange, span_to_range};
use crate::references::MAX_DISPATCH_SCAN_DEPTH;
use crate::rename::TextEdit;
use crate::rename_safety::{RenameRefusal, walk_document};

const NAMES_A_DEFINITION: Traits = Traits::INSTALLS_NAMED_DEFINITION.union(Traits::IS_OO_METACLASS);

/// Whether the source at `span` is substituted at run time (`$n`, `[name]`)
/// rather than being the name it stands for.
#[must_use]
pub fn is_computed_word(source: &str, span: Span) -> bool {
    source
        .get(span.start() as usize..span.end() as usize)
        .is_some_and(tcl_syntax::naming::is_dynamic_word)
}

/// Whether the last name of the word at `span` is substituted at run time:
/// `$n`, `$::n` and `a::$n`, but not `${n}::work`.
#[must_use]
pub fn has_computed_tail(source: &str, analysis: &AnalysisResult, span: Span) -> bool {
    if !is_computed_word(source, span) {
        return false;
    }
    let word = &source[span.start() as usize..span.end() as usize];
    let config = LexerConfig::from_grammar(crate::profile_for_dialect(&analysis.dialect).grammar);
    let tokens = Lexer::with_config(word, config).tokenise_all();
    // A `::` in the literal text after the last substitution starts the tail.
    tokens.is_ok_and(|tokens| {
        tokens
            .iter()
            .rfind(|token| {
                matches!(
                    token.kind,
                    TokenType::Var | TokenType::Cmd | TokenType::ExprSugar
                )
            })
            .is_some_and(|last| !word[last.span.end() as usize..].contains("::"))
    })
}

/// The literal list elements through which a `foreach` in this document
/// names the command `qualified` to a definition command in its body.
///
/// `Err` when such a loop also builds another name from the same variable
/// (`${n}_helper`): the element carries both, so no edit renames one alone.
/// `Err` too when the element is only part of the command's own name
/// (`${n}::work`, `a-$n`): replacing it does not give the new name.
///
/// `declaration` is the definition's own name span; when it is computed and no
/// loop element supplies it, there is nothing to rewrite and the rename is
/// refused too.
pub(crate) fn naming_elements(
    source: &str,
    analysis: &AnalysisResult,
    line_index: &LineIndex,
    qualified: &str,
    declaration: Span,
) -> Result<Vec<Span>, RenameRefusal> {
    let dialect = crate::profile_for_dialect(&analysis.dialect);
    let registry = crate::registry_for_dialect_profile(dialect);
    let mut elements: Vec<Span> = Vec::new();
    let mut entangled: Option<Span> = None;
    let mut partial: Option<Span> = None;
    walk_document(source, dialect, analysis, &mut |cmd| {
        let [_, var, list, body] = cmd.argv.as_slice() else {
            return;
        };
        let is_loop = cmd
            .texts
            .first()
            .and_then(|head| registry.get(head))
            .is_some_and(|spec| spec.analyser_hook == Some(AnalyserHookId::Foreach));
        if !is_loop || body.kind != TokenType::Str {
            return;
        }
        let Some(var) = word_text(source, *var) else {
            return;
        };
        let namespace = crate::definition::namespace_context_at(
            &analysis.global_scope,
            body.span.start(),
            &analysis.namespace_overrides,
        );
        let (start, end) = crate::references::strip_outer_braces(source, body.span);
        let commands = segment_commands_with_offset_and_config(
            &source[start..end],
            u32::try_from(start).unwrap_or(0),
            LexerConfig::from_grammar(dialect.grammar),
        );
        // The words that name a definition, with the loop variable in them.
        let templates: Vec<String> = commands
            .iter()
            .filter(|inner| {
                registry
                    .get(inner.name())
                    .is_some_and(|spec| spec.traits.intersects(NAMES_A_DEFINITION))
            })
            .flat_map(|inner| {
                words_from_var(registry, inner, var, &[ArgRole::Name, ArgRole::CommandName])
            })
            .collect();
        let carries_more = joins_a_longer_word(&source[start..end], var)
            || commands.iter().any(|inner| {
                !words_from_var(registry, inner, var, &[ArgRole::NamespaceName]).is_empty()
            });
        for element in list_elements(source, *list) {
            let value = &source[element.start() as usize..element.end() as usize];
            let (same, other): (Vec<&String>, Vec<&String>) = templates.iter().partition(|text| {
                substitute(text, var, value)
                    .is_some_and(|name| tcl_syntax::naming::qualify(&namespace, &name) == qualified)
            });
            if same.is_empty() {
                continue;
            }
            elements.push(element);
            if !same.iter().all(|text| is_the_tail(text, var)) {
                partial = Some(element);
            }
            if carries_more || !other.is_empty() {
                entangled = Some(element);
            }
        }
    });
    let refuse =
        |reason: String, at: Span| Err(RenameRefusal::at(reason, source, line_index, Some(at)));
    if let Some(element) = partial {
        return refuse(
            format!(
                "cannot rename `{qualified}`: the loop builds the name from this list element and \
                 other text, so changing the element would not give the new name."
            ),
            element,
        );
    }
    if let Some(element) = entangled {
        return refuse(
            format!(
                "cannot rename `{qualified}`: the loop that takes the name from this list element \
                 also builds another name from it, so changing the element would rename both."
            ),
            element,
        );
    }
    if elements.is_empty() && is_computed_word(source, declaration) {
        return refuse(
            format!(
                "cannot rename `{qualified}`: its definition takes the name from a value \
                 computed at run time, so there is no written name to change."
            ),
            declaration,
        );
    }
    elements.sort_by_key(|span| span.start());
    elements.dedup();
    Ok(elements)
}

/// The bodies a loop evaluates in several namespaces: that of `namespace eval
/// $n {…}` in `foreach n {a b} {…}`. A name written there stands for a command
/// in each of them.
#[must_use]
pub fn bodies_in_several_namespaces(source: &str, dialect: &str) -> Vec<Span> {
    let profile = crate::profile_for_dialect(dialect);
    let mut walk = NamespaceLoops {
        source,
        registry: crate::registry_for_dialect_profile(profile),
        config: LexerConfig::from_grammar(profile.grammar),
        vars: Vec::new(),
        found: Vec::new(),
    };
    if source.contains('$') {
        walk.region(0, source.len(), 0);
    }
    walk.found
}

/// Refuse a rename that edits a name in one of
/// [`bodies_in_several_namespaces`], since the commands of the other
/// namespaces keep the old name everywhere else.
pub(crate) fn refuse_several_namespaces(
    source: &str,
    analysis: &AnalysisResult,
    line_index: &LineIndex,
    edits: &[TextEdit],
) -> Result<(), RenameRefusal> {
    let start_of = |range: &LspRange| (range.start_line, range.start_character);
    for body in bodies_in_several_namespaces(source, &analysis.dialect) {
        let range = span_to_range(source, line_index, body);
        let within = start_of(&range)..(range.end_line, range.end_character);
        if edits
            .iter()
            .any(|edit| !edit.new_text.starts_with("::") && within.contains(&start_of(&edit.range)))
        {
            return Err(RenameRefusal::at(
                SEVERAL_NAMESPACES.to_owned(),
                source,
                line_index,
                Some(body),
            ));
        }
    }
    Ok(())
}

/// Why [`bodies_in_several_namespaces`] refuse a rename.
pub const SEVERAL_NAMESPACES: &str = "cannot rename this: a loop evaluates the body it is written \
     in for several namespaces, so the one name stands for a command in each of them.";

struct NamespaceLoops<'a> {
    source: &'a str,
    registry: &'a CommandRegistry,
    config: LexerConfig,
    /// The variables of the enclosing loops that run more than once.
    vars: Vec<String>,
    found: Vec<Span>,
}

impl NamespaceLoops<'_> {
    fn region(&mut self, start: usize, end: usize, depth: u32) {
        if start >= end || MAX_DISPATCH_SCAN_DEPTH.exceeded(depth) {
            return;
        }
        let commands = segment_commands_with_offset_and_config(
            &self.source[start..end],
            u32::try_from(start).unwrap_or(0),
            self.config,
        );
        for command in &commands {
            let args: Vec<&str> = command.texts.iter().skip(1).map(String::as_str).collect();
            let known = self.vars.len();
            self.enter_loop(command);
            let repeated = self.vars.iter().any(|var| {
                !words_from_var(self.registry, command, var, &[ArgRole::NamespaceName]).is_empty()
            });
            for at in self
                .registry
                .arg_indices_for_role(command.name(), &args, ArgRole::Body)
            {
                let Some(body) = command.argv.get(at + 1) else {
                    continue;
                };
                if body.kind != TokenType::Str {
                    continue;
                }
                if repeated {
                    self.found.push(body.span);
                } else {
                    let (start, end) =
                        crate::references::strip_outer_braces(self.source, body.span);
                    self.region(start, end, depth + 1);
                }
            }
            self.vars.truncate(known);
        }
    }

    /// Note the variables `command` gives more than one value in turn.
    fn enter_loop(&mut self, command: &SegmentedCommand) {
        let is_loop = self
            .registry
            .get(command.name())
            .is_some_and(|spec| spec.analyser_hook == Some(AnalyserHookId::Foreach));
        if !is_loop || command.argv.len() < 4 {
            return;
        }
        for pair in command.argv[1..command.argv.len() - 1].as_chunks::<2>().0 {
            let [vars, list] = pair.map(|word| {
                word_text(self.source, word)
                    .and_then(|text| tcl_syntax::list::split_list_raw(text).ok())
            });
            let Some(vars) = vars else { continue };
            if list.is_none_or(|list| list.len() > vars.len()) {
                self.vars.extend(vars.into_iter().map(str::to_owned));
            }
        }
    }
}

/// The arguments of `command` in one of `roles` that read `var`.
fn words_from_var(
    registry: &CommandRegistry,
    command: &SegmentedCommand,
    var: &str,
    roles: &[ArgRole],
) -> Vec<String> {
    let args: Vec<&str> = command.texts.iter().skip(1).map(String::as_str).collect();
    roles
        .iter()
        .flat_map(|&role| registry.arg_indices_for_role(command.name(), &args, role))
        .filter(|&at| {
            command
                .argv
                .get(at + 1)
                .is_some_and(|word| word.kind != TokenType::Str)
        })
        .filter_map(|at| command.texts.get(at + 1))
        .filter(|text| substitute(text, var, "").is_some())
        .cloned()
        .collect()
}

/// The text of a word written without substitution.
fn word_text(source: &str, token: Token) -> Option<&str> {
    let (start, end) = match token.kind {
        TokenType::Str => crate::references::strip_outer_braces(source, token.span),
        TokenType::Esc => (token.span.start() as usize, token.span.end() as usize),
        _ => return None,
    };
    source.get(start..end)
}

/// The spans of a literal list word's elements that are written as they read.
fn list_elements(source: &str, list: Token) -> Vec<Span> {
    let Some(text) = word_text(source, list) else {
        return Vec::new();
    };
    let base = source.as_ptr() as usize;
    tcl_syntax::list::split_list_raw(text)
        .unwrap_or_default()
        .into_iter()
        .filter(|element| !element.is_empty() && !element.contains(['\\', '$', '[']))
        .filter_map(|element| {
            let start = u32::try_from(element.as_ptr() as usize - base).ok()?;
            let len = u32::try_from(element.len()).ok()?;
            Some(Span::new(start, start + len))
        })
        .collect()
}

/// Byte ranges of the reads of `var` in `text`: `$var` and `${var}`.
fn reads_of(text: &str, var: &str) -> Vec<std::ops::Range<usize>> {
    text.match_indices('$')
        .filter_map(|(at, _)| {
            let rest = &text[at + 1..];
            if let Some(braced) = rest.strip_prefix('{') {
                let after = braced.strip_prefix(var)?;
                return after.starts_with('}').then(|| at..at + var.len() + 3);
            }
            let after = rest.strip_prefix(var)?;
            (!after.starts_with(|c: char| is_name_char(c) || c == '(') && !after.starts_with("::"))
                .then(|| at..at + var.len() + 1)
        })
        .collect()
}

fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// `text` with every read of `var` replaced by `value`; `None` when it reads
/// `var` nowhere or something else in it is computed too.
fn substitute(text: &str, var: &str, value: &str) -> Option<String> {
    let reads = reads_of(text, var);
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for read in &reads {
        out.push_str(&text[from..read.start]);
        out.push_str(value);
        from = read.end;
    }
    out.push_str(&text[from..]);
    (!reads.is_empty() && !tcl_syntax::naming::is_dynamic_word(&out)).then_some(out)
}

/// Whether `text` ends in one read of `var` that is the whole last component
/// of the name, and reads it nowhere else.
fn is_the_tail(text: &str, var: &str) -> bool {
    matches!(reads_of(text, var).as_slice(), [read]
        if read.end == text.len() && (read.start == 0 || text[..read.start].ends_with("::")))
}

/// Whether some read of `var` in `body` is glued to more name text, so the
/// word built there names something other than the element.
fn joins_a_longer_word(body: &str, var: &str) -> bool {
    reads_of(body, var).into_iter().any(|read| {
        let after = &body[read.end..];
        body[..read.start].ends_with(is_name_char)
            || after.starts_with(is_name_char)
            || after.starts_with("::")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_computed_to_its_tail_unless_a_literal_name_ends_it() {
        let analysis = tcl_compiler::analyser::Analyser::new()
            .analyse("", "tcl8.6")
            .clone();
        for (word, computed) in [
            ("$n", true),
            ("$::n", true),
            ("${ns::n}", true),
            ("a::$n", true),
            ("a::${n}_x", true),
            ("[name ::a]", true),
            ("${n}::work", false),
            ("$::n::${m}::work", false),
            ("[name]::work", false),
            ("a::work", false),
        ] {
            let span = Span::new(0, u32::try_from(word.len()).expect("short"));
            assert_eq!(has_computed_tail(word, &analysis, span), computed, "{word}");
        }
    }
}
