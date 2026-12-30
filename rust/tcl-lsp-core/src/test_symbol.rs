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

//! Tests, test constraints and match modes as **navigable symbols** — the one
//! entry point every provider resolves such a name through.
//!
//! The analyser records every word that names one
//! ([`AnalysisResult::test_names`]); nothing here knows a command name.
//!
//! A constraint or a match mode belongs to the interpreter that runs the
//! file, so its definition may be in any file linked by `source`. A test
//! belongs to its own file: another file may have a test of the same name.
//!
//! A name the test package defines itself (`unix`, `glob`) has no definition
//! in any document. It can be looked up and completed, not renamed.

use tcl_compiler::analyser::{AnalysisResult, TestNameUse};
use tcl_lexer::{LineIndex, Span};
use tcl_registry::test_call::{TestCallSpec, TestPart};
use tcl_registry::{CommandRegistry, CommandSpec, DefinedSymbolKind};

mod other_places;

pub use other_places::{FileText, place_left_behind};

use crate::completion::{CompletionEdit, CompletionItem, CompletionKind};
use crate::rename_safety::RenameRefusal;

/// The name written at byte `offset`. A `$name` is a variable and answers
/// nothing here, even where its value is known to name a constraint.
#[must_use]
pub fn test_name_at(analysis: &AnalysisResult, offset: u32) -> Option<&TestNameUse> {
    analysis
        .test_names
        .iter()
        .find(|name| name.spelled && name.span.start() <= offset && offset <= name.span.end())
}

/// [`test_name_at`] for a line and a UTF-16 column.
#[must_use]
pub fn test_name_at_position<'a>(
    source: &str,
    analysis: &'a AnalysisResult,
    line: u32,
    character: u32,
) -> Option<&'a TestNameUse> {
    if analysis.test_names.is_empty() {
        return None;
    }
    let line_index = LineIndex::new(source);
    test_name_at(
        analysis,
        crate::definition::byte_offset_at(&line_index, source, line, character),
    )
}

/// Why the variable at a line and a UTF-16 column can't be renamed: it is the
/// array the test package reads the constraints from.
#[must_use]
pub fn constraint_array_refusal(
    source: &str,
    analysis: &AnalysisResult,
    registry: &CommandRegistry,
    line: u32,
    character: u32,
) -> Option<RenameRefusal> {
    if analysis.qualified_var_refs.is_empty() {
        return None;
    }
    let line_index = LineIndex::new(source);
    let offset = crate::definition::byte_offset_at(&line_index, source, line, character);
    let array = analysis.qualified_var_refs.iter().find(|variable| {
        let span = variable.span;
        span.start() <= offset
            && offset <= span.end()
            && registry.is_constraint_array(&variable.qualified_name)
    })?;
    let reason = format!(
        "cannot rename `{}`: the test package reads the constraints from it.",
        array.qualified_name
    );
    Some(RenameRefusal::at(
        reason,
        source,
        &line_index,
        Some(array.span),
    ))
}

/// Whether other files can use or define the name.
#[must_use]
pub fn is_shared(kind: DefinedSymbolKind) -> bool {
    kind != DefinedSymbolKind::Test
}

fn same_name(target: &TestNameUse, other: &TestNameUse) -> bool {
    other.kind == target.kind && other.name == target.name
}

/// Where the document defines what `target` names, in source order.
#[must_use]
pub fn definition_spans(analysis: &AnalysisResult, target: &TestNameUse) -> Vec<Span> {
    analysis
        .test_names
        .iter()
        .filter(|name| name.defines && same_name(target, name))
        .map(|name| name.span)
        .collect()
}

/// Every word of the document that names what `target` names, with whether it
/// defines it.
#[must_use]
pub fn occurrences(
    analysis: &AnalysisResult,
    target: &TestNameUse,
    include_definitions: bool,
) -> Vec<(Span, bool)> {
    analysis
        .test_names
        .iter()
        .filter(|name| same_name(target, name) && (include_definitions || !name.defines))
        .map(|name| (name.span, name.defines))
        .collect()
}

/// A name the test package defines, with a description where it has one.
struct PackageName {
    name: &'static str,
    detail: &'static str,
}

fn test_specs(registry: &CommandRegistry) -> impl Iterator<Item = (&CommandSpec, TestCallSpec)> {
    registry.command_names().filter_map(|name| {
        let spec = registry.get(name)?;
        Some((spec, spec.test_call?))
    })
}

/// The names of `kind` the test package defines in the version `analysis`
/// asks for, sorted.
fn package_names(
    registry: &CommandRegistry,
    analysis: &AnalysisResult,
    kind: DefinedSymbolKind,
) -> Vec<PackageName> {
    let profile = crate::profile_for_dialect(&analysis.dialect);
    let mut names = Vec::new();
    for (spec, call) in test_specs(registry) {
        match kind {
            DefinedSymbolKind::Constraint => {
                names.extend(
                    call.constraints
                        .iter()
                        .map(|&name| PackageName { name, detail: "" }),
                );
            }
            DefinedSymbolKind::Matcher => {
                let floor =
                    crate::document_floor::DocumentFloor::new(analysis, profile).for_spec(spec);
                let flags = call.options.iter().filter(|(_, p)| *p == TestPart::Match);
                names.extend(
                    flags
                        .filter_map(|(flag, _)| spec.options.iter().find(|o| o.matches(flag)))
                        .flat_map(tcl_registry::hover::OptionSpec::value_values)
                        .filter(|value| value.available_for_version(floor))
                        .map(|value| PackageName {
                            name: value.value,
                            detail: value.detail,
                        }),
                );
            }
            DefinedSymbolKind::Test | DefinedSymbolKind::Event => {}
        }
    }
    names.sort_unstable_by_key(|name| name.name);
    names.dedup_by_key(|name| name.name);
    names
}

/// A name in the file it is written in.
pub type NameInFile<'a> = (&'a str, &'a TestNameUse);

/// Why a name can't be changed, and the word that is in the way.
pub type Hindrance<'a> = (String, Option<NameInFile<'a>>);

/// The words to replace to give `target` the name `new_name`, or why that
/// can't be done. `program` holds the names of `target`'s own file and, when
/// [`is_shared`], of the files linked to it.
///
/// Two tests may have one name without having anything to do with each other,
/// so only the one at the cursor changes.
///
/// # Errors
///
/// The reason, with the word it is about.
pub fn rename_targets<'a>(
    analysis: &AnalysisResult,
    registry: Option<&CommandRegistry>,
    target: &TestNameUse,
    new_name: &str,
    program: &[NameInFile<'a>],
) -> Result<Vec<(&'a str, Span)>, Hindrance<'a>> {
    let old = &target.name;
    let kind = noun(target.kind);
    if let Some(problem) = unusable(target.kind, new_name) {
        return Err((
            format!("cannot rename `{old}` to `{new_name}`: {problem}."),
            None,
        ));
    }
    let predefined = |name: &str| {
        registry.is_some_and(|registry| {
            package_names(registry, analysis, target.kind)
                .iter()
                .any(|known| known.name == name)
        })
    };
    if predefined(old) {
        return Err((
            format!("cannot rename `{old}`: the test package itself defines this {kind}."),
            None,
        ));
    }
    let taken = program
        .iter()
        .find(|(_, name)| name.kind == target.kind && name.name == new_name && name.name != *old);
    if taken.is_some() || predefined(new_name) {
        return Err((
            format!("cannot rename `{old}`: there is a {kind} `{new_name}` already."),
            taken.copied(),
        ));
    }
    let named: Vec<NameInFile<'a>> = program
        .iter()
        .copied()
        .filter(|(_, name)| {
            if is_shared(target.kind) {
                same_name(target, name)
            } else {
                *name == target
            }
        })
        .collect();
    if let Some(&computed) = named.iter().find(|(_, name)| !name.spelled) {
        return Err((
            format!(
                "cannot rename `{old}`: a word whose value is `{old}`, but which does not \
                 spell it, names this {kind} too."
            ),
            Some(computed),
        ));
    }
    if !named.iter().any(|(_, name)| name.defines) {
        return Err((
            format!(
                "cannot rename `{old}`: neither this file nor a file linked to it by `source` \
                 is known to define this {kind}."
            ),
            None,
        ));
    }
    Ok(named
        .into_iter()
        .map(|(file, name)| (file, name.span))
        .collect())
}

/// Why a rename of `target` has to stop at a file it is not known to be linked
/// to: the file uses the name, and nothing known to it defines it. `names` are
/// those of the file, `linked` those of the files linked to it.
#[must_use]
pub fn use_without_definition(
    target: &TestNameUse,
    names: &[&TestNameUse],
    linked: &[NameInFile<'_>],
) -> Option<String> {
    let used = names.iter().any(|name| same_name(target, name));
    let defined = names
        .iter()
        .copied()
        .chain(linked.iter().map(|&(_, name)| name))
        .any(|name| same_name(target, name) && name.defines);
    (is_shared(target.kind) && used && !defined).then(|| {
        let old = &target.name;
        let kind = noun(target.kind);
        format!(
            "cannot rename `{old}`: another file uses a {kind} `{old}`, and it is not known \
             where that file gets it from."
        )
    })
}

/// Why `name` can't be written as a name of `kind` wherever one stands.
fn unusable(kind: DefinedSymbolKind, name: &str) -> Option<&'static str> {
    if name.is_empty() {
        return Some("the name is empty");
    }
    if kind == DefinedSymbolKind::Constraint {
        // What a constraint may have in `-constraints {a || !b}` too.
        return (!tcl_registry::test_call::is_constraint_name(name))
            .then_some("a constraint can only have letters, digits, `_` and `.`");
    }
    name.contains(|c: char| c.is_whitespace() || "$[]{}\"\\;".contains(c))
        .then_some("white space and the characters `$ [ ] { } \" \\ ;` need quoting")
        .or_else(|| {
            name.starts_with('#')
                .then_some("a name that starts with `#` reads as a comment")
        })
}

/// [`rename_targets`] in one document, with the edits' spans.
///
/// # Errors
///
/// Why the name can't be changed.
pub(crate) fn rename_in_document(
    source: &str,
    analysis: &AnalysisResult,
    registry: Option<&CommandRegistry>,
    target: &TestNameUse,
    new_name: &str,
    line_index: &LineIndex,
) -> Result<Vec<Span>, RenameRefusal> {
    let names: Vec<&TestNameUse> = analysis.test_names.iter().collect();
    let program: Vec<NameInFile<'_>> = names.iter().map(|&name| ("", name)).collect();
    let refusal = |reason, span| RenameRefusal::at(reason, source, line_index, span);
    let spans = rename_targets(analysis, registry, target, new_name, &program)
        .map_err(|(reason, about)| refusal(reason, about.map(|(_, name)| name.span)))?;
    let file = FileText {
        text: source,
        names: &names,
        linked: true,
    };
    if let Some((reason, span)) =
        registry.and_then(|registry| place_left_behind(registry, target, new_name, file))
    {
        return Err(refusal(reason, Some(span)));
    }
    Ok(spans.into_iter().map(|(_, span)| span).collect())
}

fn noun(kind: DefinedSymbolKind) -> &'static str {
    match kind {
        DefinedSymbolKind::Constraint => "test constraint",
        DefinedSymbolKind::Matcher => "match mode",
        DefinedSymbolKind::Test | DefinedSymbolKind::Event => kind.label(),
    }
}

/// Hover text for `target`. `linked` holds the names of the files linked to
/// this one. `None` when nothing defines the name; see
/// [`undefined_hover_text`].
#[must_use]
pub fn hover_text(
    source: &str,
    analysis: &AnalysisResult,
    registry: Option<&CommandRegistry>,
    target: &TestNameUse,
    linked: &[NameInFile<'_>],
) -> Option<String> {
    use std::fmt::Write as _;
    let mut text = format!("**{}** `{}`", noun(target.kind), target.name);
    if target.kind == DefinedSymbolKind::Test {
        test_details(&mut text, analysis, target);
        return Some(text);
    }
    let here = definition_spans(analysis, target);
    for span in &here {
        let _ = write!(text, "\n\n```tcl\n{}\n```", line_of(source, *span));
    }
    let mut files: Vec<&str> = linked
        .iter()
        .filter(|(_, name)| name.defines && same_name(target, name))
        .map(|(uri, _)| uri.rsplit('/').next().unwrap_or(uri))
        .collect();
    files.sort_unstable();
    files.dedup();
    if !files.is_empty() {
        let _ = write!(text, "\n\nDefined in `{}`.", files.join("`, `"));
    }
    let known = registry
        .into_iter()
        .flat_map(|registry| package_names(registry, analysis, target.kind))
        .find(|known| known.name == target.name);
    if let Some(known) = &known {
        text.push_str("\n\nDefined by the test package.");
        if !known.detail.is_empty() {
            let _ = write!(text, " {}", known.detail);
        }
    }
    if here.is_empty() && files.is_empty() && known.is_none() {
        return None;
    }
    let uses = occurrences(analysis, target, false).len();
    let _ = write!(
        text,
        "\n\n{uses} use{} in this file.",
        if uses == 1 { "" } else { "s" }
    );
    Some(text)
}

/// Hover text for a constraint or a match mode without a definition.
#[must_use]
pub fn undefined_hover_text(target: &TestNameUse) -> String {
    let effect = match target.kind {
        DefinedSymbolKind::Constraint => " A test is skipped when its constraint is not defined.",
        _ => "",
    };
    format!(
        "**{}** `{}`\n\nNo definition found in this file or in the files linked to it by \
         `source`.{effect}",
        noun(target.kind),
        target.name
    )
}

/// What a test's own words say about it.
fn test_details(text: &mut String, analysis: &AnalysisResult, target: &TestNameUse) {
    use std::fmt::Write as _;
    let at = target.span;
    let case = analysis
        .test_cases
        .iter()
        .find(|case| case.span.start() <= at.start() && at.end() <= case.span.end());
    if let Some(case) = case {
        let description = case
            .call
            .and_then(|call| case.words.get(call.description)?.value.as_deref());
        if let Some(description) = description.filter(|d| !d.trim().is_empty()) {
            let _ = write!(text, "\n\n{}", description.trim());
        }
        if !case.constraints.is_empty() {
            let names: Vec<&str> = case.constraints.iter().map(|(n, _)| n.as_str()).collect();
            let _ = write!(text, "\n\nConstraints: `{}`", names.join("`, `"));
        }
    }
    let same = definition_spans(analysis, target).len();
    if same > 1 {
        let _ = write!(text, "\n\n{same} tests in this file have this name.");
    }
}

/// The line `span` starts on, without the space around it.
fn line_of(source: &str, span: Span) -> &str {
    let at = span.start() as usize;
    let start = source[..at].rfind('\n').map_or(0, |newline| newline + 1);
    let end = source[at..]
        .find('\n')
        .map_or(source.len(), |newline| at + newline);
    source[start..end].trim()
}

/// The names that fit at the cursor, where a constraint or a match mode is
/// being typed; `None` elsewhere. `linked` gives the names of the files linked
/// to this one; it is asked only for such a word.
#[must_use]
pub fn completions<'a>(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
    registry: &CommandRegistry,
    linked: impl FnOnce() -> Vec<NameInFile<'a>>,
) -> Option<Vec<CompletionItem>> {
    let line_index = LineIndex::new(source);
    let offset = crate::definition::byte_offset_at(&line_index, source, line, character);
    let (kind, partial) = name_being_typed(source, offset, analysis, registry)?;
    let linked = linked();
    let mut found: Vec<(&str, String)> = Vec::new();
    for known in package_names(registry, analysis, kind) {
        found.push((known.name, known.detail.to_owned()));
    }
    // The word being typed is not a reason to offer itself.
    let own = analysis.test_names.iter().filter(|name| name.defines);
    found.extend(
        own.filter(|name| name.kind == kind)
            .map(|name| (name.name.as_str(), String::new())),
    );
    found.extend(
        linked
            .iter()
            .filter(|(_, name)| name.defines && name.kind == kind)
            .map(|(uri, name)| {
                let file = uri.rsplit('/').next().unwrap_or(uri);
                (name.name.as_str(), format!("defined in {file}"))
            }),
    );
    found.sort_by(|a, b| a.0.cmp(b.0));
    found.dedup_by(|a, b| a.0 == b.0);
    let start_char = character.checked_sub(u32::try_from(partial.encode_utf16().count()).ok()?)?;
    Some(crate::completion::filtered_items(
        &partial,
        found
            .into_iter()
            .map(|(name, detail)| CompletionItem {
                label: name.to_owned(),
                insert_text: name.to_owned(),
                kind: CompletionKind::EnumValue,
                detail: Some(if detail.is_empty() {
                    noun(kind).to_owned()
                } else {
                    detail
                }),
                text_edit: Some(CompletionEdit {
                    start_char,
                    end_char: character,
                    new_text: name.to_owned(),
                }),
                ..CompletionItem::default()
            })
            .collect(),
    ))
}

/// The kind of name written at `offset`, and what there is of it.
fn name_being_typed(
    source: &str,
    offset: u32,
    analysis: &AnalysisResult,
    registry: &CommandRegistry,
) -> Option<(DefinedSymbolKind, String)> {
    let profile = crate::profile_for_dialect(&analysis.dialect);
    let words = crate::cursor_command::words_at(source, offset as usize, registry, profile)?;
    let (head, args) = words.split_first()?;
    let (_, spec) = crate::command_head::spec_at(registry, head, analysis, offset)?;
    let typed = args.len().checked_sub(1)?;
    if let Some(symbol) = spec.defines_symbol
        && symbol.kind == DefinedSymbolKind::Constraint
        && usize::from(symbol.name_arg) == typed
    {
        return Some((symbol.kind, args[typed].clone()));
    }
    let call = spec.test_call?;
    let part_of = |flag: &str| {
        call.options
            .iter()
            .find(|(name, _)| *name == flag)
            .map(|&(_, part)| part)
    };
    let (part, value) = if let Some(value) = args
        .last()
        .filter(|word| call.packed_at(args.len()).is_some() && word.trim_start().starts_with('-'))
    {
        let config = tcl_lexer::LexerConfig::from_grammar(profile.grammar);
        let options: Vec<String> =
            tcl_compiler::segmenter::segment_commands_with_offset_and_config(value, 0, config)
                .into_iter()
                .flat_map(|command| command.texts)
                .collect();
        let at = options.len().checked_sub(1).filter(|at| at % 2 == 1)?;
        (part_of(&options[at - 1])?, options[at].clone())
    } else if typed > call.first_part && (typed - call.first_part) % 2 == 1 {
        (part_of(&args[typed - 1])?, args[typed].clone())
    } else {
        // Without option names, only the finished call tells which word this is.
        let written = analysis.test_cases.iter().any(|case| {
            let part = case.call.and_then(|call| call.part(TestPart::Constraints));
            part.and_then(|part| case.words.get(part))
                .is_some_and(|word| word.span.start() <= offset && offset <= word.span.end())
        });
        (
            written.then_some(TestPart::Constraints)?,
            args[typed].clone(),
        )
    };
    match part {
        TestPart::Match => Some((DefinedSymbolKind::Matcher, value.trim_start().to_owned())),
        // With a `$` or a `[` it is an expression over other things.
        TestPart::Constraints if !value.contains(['$', '[']) => {
            let start = value
                .rfind(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '.' | ':')))
                .map_or(0, |at| {
                    at + value[at..].chars().next().map_or(1, char::len_utf8)
                });
            Some((DefinedSymbolKind::Constraint, value[start..].to_owned()))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests;
