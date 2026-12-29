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

//! Hover and completion for the words of a class definition: `method`,
//! `superclass` and the rest, and the class and method names they take.
//!
//! Which words exist, what they take and what they do is registry data, so
//! this module names none of them.

use tcl_compiler::analyser::AnalysisResult;
use tcl_registry::CommandRegistry;
use tcl_registry::definer::{
    DefinitionBodyGrammar, MemberRefKind, MemberSpec, MethodReach, TclOoDefinitionSide,
};

use crate::completion::{CompletionItem, CompletionKind};
use crate::definition::MethodBucket;

/// The place a definition word is written.
#[derive(Clone, Copy)]
pub(crate) struct DefinitionPosition<'a> {
    pub(crate) source: &'a str,
    pub(crate) line: u32,
    pub(crate) character: u32,
    pub(crate) offset: u32,
    pub(crate) analysis: &'a AnalysisResult,
    pub(crate) registry: &'a CommandRegistry,
    pub(crate) profile: &'static tcl_dialect::DialectProfile,
}

impl DefinitionPosition<'_> {
    /// The grammar of the definition body at the cursor.
    fn body_grammar(&self) -> Option<&'static DefinitionBodyGrammar> {
        crate::oo_body::definition_grammar_at(
            self.source,
            self.offset,
            self.registry,
            tcl_lexer::LexerConfig::for_file_grammar(self.profile.grammar),
            Some(self.profile.surface_query()),
        )
    }

    /// The class whose definition the cursor is in.
    fn class(&self) -> Option<&str> {
        crate::definition::enclosing_class_at(self.analysis, self.offset)
    }

    fn side(&self) -> TclOoDefinitionSide {
        if self.class().is_some() {
            TclOoDefinitionSide::Class
        } else {
            TclOoDefinitionSide::Object
        }
    }

    /// The member `word` names where the cursor is.
    fn member(
        &self,
        grammar: &DefinitionBodyGrammar,
        word: &str,
        side: TclOoDefinitionSide,
    ) -> Option<&'static MemberSpec> {
        let dialect = Some(self.profile.surface_query());
        grammar
            .tcloo_definition_member(word, side, dialect)
            .or_else(|| grammar.member_named(word, dialect))
    }

    /// The words of the command at the cursor before the one being typed.
    fn words_before(&self) -> Option<Vec<String>> {
        let (head, mut args, argument) = crate::signature_help::command_context_with_args(
            self.source,
            self.line,
            self.character,
            self.profile,
            self.registry,
        )?;
        args.truncate(argument as usize);
        args.insert(0, head);
        Some(args)
    }
}

/// Hover for a definition word at the start of a statement in a class body.
pub(crate) fn definition_word_hover(at: DefinitionPosition<'_>, word: &str) -> Option<String> {
    let line_start = at.source[..at.offset as usize]
        .rfind('\n')
        .map_or(0, |i| i + 1);
    let before = at.source[line_start..at.offset as usize]
        .trim_end_matches(|c: char| !c.is_whitespace() && !matches!(c, ';' | '{'));
    if !(before.trim().is_empty() || before.trim_end().ends_with([';', '{'])) {
        return None;
    }
    let grammar = at.body_grammar()?;
    let side = at.side();
    let member = at.member(grammar, word, side)?;
    let help = at.registry.definition_word_help(member.keyword, side)?;
    let definer = side.namespace().trim_start_matches("::");
    Some(format!(
        "**`{}`** in a class definition\n\n{help}\n\nAlso written `{definer} … {}`.",
        member.keyword, member.keyword
    ))
}

/// The definition words that may start a statement at the cursor.
pub(crate) fn definition_word_items(
    at: DefinitionPosition<'_>,
    partial: &str,
) -> Vec<CompletionItem> {
    if at.words_before().is_some() {
        return Vec::new();
    }
    let Some(grammar) = at.body_grammar() else {
        return Vec::new();
    };
    let side = at.side();
    let dialect = at.profile.surface_query();
    grammar
        .members
        .iter()
        .filter(|member| member.keyword.starts_with(partial))
        .filter(|member| {
            member
                .surface
                .is_none_or(|surface| tcl_dialect::model::surface_admits(surface, Some(&dialect)))
        })
        .filter(|member| at.member(grammar, member.keyword, side).is_some())
        .map(|member| CompletionItem {
            label: member.keyword.to_owned(),
            insert_text: member.keyword.to_owned(),
            detail: at
                .registry
                .definition_word_help(member.keyword, side)
                .map(str::to_owned),
            // Before procedures and built-in commands.
            sort_text: Some(format!("0_{}", member.keyword)),
            ..CompletionItem::default()
        })
        .collect()
}

/// The class or method names for the argument of a definition word:
/// `superclass`, `mixin`, `export`, `filter` and the like, in a class body or
/// after `oo::define C`.
pub(crate) fn definition_argument_items(
    at: DefinitionPosition<'_>,
    partial: &str,
) -> Option<Vec<CompletionItem>> {
    let words = at.words_before()?;
    let head = words.first()?;
    let in_body = at.body_grammar().and_then(|grammar| {
        at.member(grammar, head, at.side())
            .map(|member| (member, None))
    });
    let (member, target) = match in_body {
        Some(found) => found,
        None => {
            let grammar = at.registry.get(head)?.definition_body?;
            let word = words.get(2)?;
            (
                at.member(grammar, word, TclOoDefinitionSide::Class)?,
                words.get(1),
            )
        }
    };
    let class = target
        .and_then(|name| {
            tcl_compiler::analyser::class_hierarchy::resolve_written_class_name(
                name,
                &at.analysis.all_classes,
            )
        })
        .or_else(|| at.class().map(str::to_owned));
    let mut items = match member.all_args_ref? {
        MemberRefKind::Class => class_items(at.analysis, class.as_deref()),
        MemberRefKind::Method => crate::completion::method_items_reaching(
            at.analysis,
            Some(at.registry),
            (class.as_deref()?, MethodBucket::Instance),
            None,
            MethodReach::SelfDispatch,
            at.profile,
        )?,
    };
    items.retain(|item| item.label.starts_with(partial) || item.insert_text.starts_with(partial));
    (!items.is_empty()).then_some(items)
}

/// Every class the document knows, except `definition`.
fn class_items(analysis: &AnalysisResult, definition: Option<&str>) -> Vec<CompletionItem> {
    let mut names: Vec<&String> = analysis
        .all_classes
        .keys()
        .filter(|name| Some(name.as_str()) != definition)
        .collect();
    names.sort_unstable();
    names
        .into_iter()
        .map(|name| CompletionItem {
            label: tcl_syntax::naming::key_tail(name).to_owned(),
            insert_text: name.clone(),
            kind: CompletionKind::Function,
            detail: Some(format!("class {name}")),
            ..CompletionItem::default()
        })
        .collect()
}
