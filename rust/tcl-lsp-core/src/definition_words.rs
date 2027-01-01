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

use tcl_compiler::analyser::{AnalysisResult, ClassDef};
use tcl_registry::CommandRegistry;
use tcl_registry::definer::{
    DefinerFamily, DefinitionBodyGrammar, MemberKind, MemberRefKind, MemberSpec, MethodReach,
    TclOoDefinitionSide,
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
    /// The definition body at the cursor.
    fn body(&self) -> Option<crate::oo_body::DefinitionBody> {
        crate::oo_body::definition_body_at(
            self.source,
            self.offset,
            self.registry,
            tcl_lexer::LexerConfig::for_file_grammar(self.profile.grammar),
            Some(self.profile.surface_query()),
        )
    }

    /// The statement that the definer call `definer` starts, before any of its
    /// definition words.
    fn definer_statement(
        &self,
        grammar: &'static DefinitionBodyGrammar,
        definer: &[String],
    ) -> Statement {
        let hook = definer
            .first()
            .and_then(|head| self.registry.get(head))
            .and_then(|spec| spec.analyser_hook)
            .and_then(TclOoDefinitionSide::for_hook);
        let resolve = |word: &String| {
            tcl_compiler::analyser::class_hierarchy::resolve_written_class_name(
                word,
                &self.analysis.all_classes,
            )
        };
        let target = match hook {
            Some(TclOoDefinitionSide::Object) => definer
                .get(1)
                .and_then(|word| crate::completion::dispatch_receiver_of(word, self.profile))
                .and_then(|(receiver, is_dollar)| {
                    crate::definition::receiver_class_and_bucket_at(
                        self.analysis,
                        &receiver,
                        is_dollar,
                        self.offset,
                    )
                })
                .map(|(class, bucket)| (class.clone(), bucket)),
            Some(TclOoDefinitionSide::Class) => definer
                .get(1)
                .and_then(resolve)
                .map(|class| (class, MethodBucket::Instance)),
            // `oo::class create NAME { … }`.
            None => crate::definition::enclosing_class_at(self.analysis, self.offset)
                .map(str::to_owned)
                .or_else(|| definer.iter().skip(1).find_map(resolve))
                .map(|class| (class, MethodBucket::Instance)),
        };
        Statement {
            grammar,
            side: hook.unwrap_or(TclOoDefinitionSide::Class),
            target,
            words: Vec::new(),
        }
    }

    /// The words of the command at the cursor before the one being typed.
    fn words_before(&self) -> Vec<String> {
        let Some((head, mut args, argument)) = crate::signature_help::command_context_with_args(
            self.source,
            self.line,
            self.character,
            self.profile,
            self.registry,
        ) else {
            return Vec::new();
        };
        args.truncate(argument as usize);
        args.insert(0, head);
        args
    }

    /// The definition statement at the cursor, in a definition body or after
    /// `oo::define C`, past any wrapper (`self`, `private`).
    fn statement(&self) -> Option<Statement> {
        let mut words = self.words_before();
        let mut statement = if let Some(body) = self.body() {
            let mut statement = self.definer_statement(body.grammar, &body.definer);
            for wrapper in &body.wrappers {
                let member = self.member(&statement, wrapper)?;
                statement.wrap(member);
            }
            statement
        } else {
            let spec = self.registry.get(words.first()?)?;
            TclOoDefinitionSide::for_hook(spec.analyser_hook?)?;
            if words.len() < 2 {
                return None;
            }
            let operands = words.split_off(2);
            let statement = self.definer_statement(spec.definition_body?, &words);
            words = operands;
            statement
        };
        statement.words = words;
        while let Some(member) = statement
            .words
            .first()
            .and_then(|word| self.member(&statement, word))
            .filter(|member| member.kind == MemberKind::Wrapper)
        {
            statement.wrap(member);
            statement.words.remove(0);
        }
        Some(statement)
    }

    /// The member `word` names in `statement`.
    fn member(&self, statement: &Statement, word: &str) -> Option<&'static MemberSpec> {
        let dialect = Some(self.profile.surface_query());
        let grammar = statement.grammar;
        if grammar.family == DefinerFamily::TclOo {
            grammar.tcloo_definition_member(word, statement.side, dialect)
        } else {
            grammar.member_named(word, dialect)
        }
    }

    /// The class and side whose member `name`, the word at the cursor, the
    /// statement there moves to another name.
    pub(crate) fn moved_member(&self, name: &str) -> Option<(String, MethodBucket)> {
        let statement = self.statement()?;
        let (word, before) = statement.words.split_first()?;
        let mut words = before.to_vec();
        words.push(name.to_owned());
        words.push(String::new());
        let retraction = self.member(&statement, word)?.retraction?;
        let split = retraction.split(&words);
        (split.arrives_at.is_some() && split.retracted.len() == before.len() + 1)
            .then_some(statement.target)?
    }

    /// What `member` does, when the registry says.
    fn help(&self, statement: &Statement, member: &MemberSpec) -> Option<&'static str> {
        (statement.grammar.family == DefinerFamily::TclOo)
            .then(|| {
                self.registry
                    .definition_word_help(member.keyword, statement.side)
            })
            .flatten()
    }
}

/// The part of a definition statement written before the cursor.
struct Statement {
    grammar: &'static DefinitionBodyGrammar,
    side: TclOoDefinitionSide,
    /// The class whose members the statement defines, and which side of it.
    target: Option<(String, MethodBucket)>,
    /// From the definition word on.
    words: Vec<String>,
}

impl Statement {
    /// Step inside the wrapper `member`.
    fn wrap(&mut self, member: &MemberSpec) {
        let side = self.side.wrapped_by(member);
        if side != self.side
            && let Some((_, bucket)) = &mut self.target
        {
            *bucket = MethodBucket::Class;
        }
        self.side = side;
    }
}

/// Hover for a definition word.
pub(crate) fn definition_word_hover(at: DefinitionPosition<'_>, word: &str) -> Option<String> {
    let statement = at.statement().filter(|found| found.words.is_empty())?;
    let member = at.member(&statement, word)?;
    // The word of another definer, a pack's or snit's, is a command of the
    // registry with a text of its own.
    let help = at.help(&statement, member)?;
    let definer = statement.side.namespace().trim_start_matches("::");
    let keyword = member.keyword;
    Some(format!(
        "**`{keyword}`** in a definition (`{definer}`)\n\n{help}"
    ))
}

/// The definition words that may stand at the cursor.
pub(crate) fn definition_word_items(
    at: DefinitionPosition<'_>,
    partial: &str,
) -> Vec<CompletionItem> {
    let Some(statement) = at.statement().filter(|found| found.words.is_empty()) else {
        return Vec::new();
    };
    let dialect = at.profile.surface_query();
    statement
        .grammar
        .members
        .iter()
        .filter(|member| member.keyword.starts_with(partial))
        .filter(|member| {
            member
                .surface
                .is_none_or(|surface| tcl_dialect::model::surface_admits(surface, Some(&dialect)))
        })
        // `class` on a class is a prefix of `classmethod`, not a word.
        .filter(|member| {
            at.member(&statement, member.keyword)
                .is_some_and(|found| found.keyword == member.keyword)
        })
        .map(|member| CompletionItem {
            label: member.keyword.to_owned(),
            insert_text: member.keyword.to_owned(),
            detail: Some(
                at.help(&statement, member)
                    .unwrap_or("definition word")
                    .to_owned(),
            ),
            // Before procedures and built-in commands.
            sort_text: Some(format!("0_{}", member.keyword)),
            ..CompletionItem::default()
        })
        .collect()
}

/// What may follow in a definition statement: the definition word after a
/// wrapper such as `self`, or the class or method names for the argument of
/// `superclass`, `mixin`, `export`, `filter` and the like.
pub(crate) fn definition_operand_items(
    at: DefinitionPosition<'_>,
    partial: &str,
) -> Option<Vec<CompletionItem>> {
    let statement = at.statement()?;
    let Some((word, before)) = statement.words.split_first() else {
        let items = definition_word_items(at, partial);
        return (!at.words_before().is_empty() && !items.is_empty()).then_some(items);
    };
    let member = at.member(&statement, word)?;
    let target = statement
        .target
        .as_ref()
        .map(|(class, bucket)| (class.as_str(), *bucket));
    let mut items = if let Some(retraction) = member.retraction {
        // Only a member of the class itself can be taken away, and a name the
        // member arrives under is new.
        let mut words = before.to_vec();
        words.push(partial.to_owned());
        if retraction.split(&words).retracted.len() < words.len() {
            return Some(Vec::new());
        }
        let (class, bucket) = target?;
        own_method_items(at.analysis.all_classes.get(class)?, bucket)
    } else {
        match member.all_args_ref? {
            MemberRefKind::Class => {
                class_items(at, statement.grammar.family, target.map(|(class, _)| class))
            }
            MemberRefKind::Method => crate::completion::method_items_reaching(
                at.analysis,
                Some(at.registry),
                target?,
                None,
                MethodReach::SelfDispatch,
                at.profile,
            )?,
        }
    };
    items.retain(|item| item.label.starts_with(partial) || item.insert_text.starts_with(partial));
    (!items.is_empty()).then_some(items)
}

/// The methods `class` itself defines.
fn own_method_items(class: &ClassDef, bucket: MethodBucket) -> Vec<CompletionItem> {
    let methods = match bucket {
        MethodBucket::Instance => &class.methods,
        MethodBucket::Class => &class.class_methods,
    };
    let mut names: Vec<&String> = methods.keys().collect();
    names.sort_unstable();
    names
        .into_iter()
        .map(|name| CompletionItem {
            label: name.clone(),
            insert_text: name.clone(),
            detail: Some(format!("method — {}", class.qualified_name)),
            ..CompletionItem::default()
        })
        .collect()
}

/// Every class of `family` the document knows, except `definition`.
fn class_items(
    at: DefinitionPosition<'_>,
    family: DefinerFamily,
    definition: Option<&str>,
) -> Vec<CompletionItem> {
    let same_family = |class: &ClassDef| {
        at.registry
            .get(&class.metaclass)
            .and_then(|spec| spec.definition_body)
            .is_none_or(|grammar| grammar.family == family)
    };
    let mut names: Vec<&String> = at
        .analysis
        .all_classes
        .iter()
        .filter(|(name, class)| Some(name.as_str()) != definition && same_family(class))
        .map(|(name, _)| name)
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
