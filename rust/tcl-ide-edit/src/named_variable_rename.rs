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

//! Variable rename by name, for a variable whose proved plan refused only
//! because it could not account for every name.
//!
//! The words are the ones navigation relates to the variable: its own
//! occurrences and those of each alias that spells the same name (`variable x`,
//! `global ::ns::x`). An alias with a name of its own is another word and stays.
//! The renamed source is analysed again and must relate exactly the edited
//! words, and a word that may name the variable but is not among them refuses.

use std::collections::BTreeSet;
use std::ops::ControlFlow;

use tcl_binding::command_binding::SourceOriginalVariableFrame;
use tcl_binding::registry_invocation::source_structure::source_registry_words;
use tcl_binding::signature_scan::variable_symbol::{
    OriginalVariableAliasTemplate, SignatureSourceVariableOccurrence, SignatureSourceVariableSymbol,
};
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_model::executable_regions::visit_analysis_executable_commands;
use tcl_ide_model::positions::{TextEdit, span_to_range};
use tcl_ide_names::call_resolution::CallResolution;
use tcl_ide_names::instance_variables::InstanceVariable;
use tcl_ide_names::named_variables::named_occurrences;
use tcl_ide_names::variable_queries::source_frame_extent;
use tcl_ide_names::variable_symbol::{
    NavigationVariable, instance_navigation, reference_spans, select_navigation,
};
use tcl_lexer::{LineIndex, SourceImage, Span};
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::{ArgRole, FrameLevel};
use tcl_syntax::naming;

use crate::RenameRefusal;

/// Reasons with which the proved plan says it could not see enough.
pub const UNSELECTED: &str = "cannot prove the original variable selected by this occurrence";
pub const UNACCOUNTED: &str =
    "cannot account for every original variable name, alias target and read in this document";
/// Only version-less documents are analysed again after the edit, and one name
/// computed anywhere in them ends that comparison.
pub const UNCONFIRMED: &str = "the generated rename does not preserve its complete original source occurrence, alias, scope and formal topology";

pub const TAKEN: &str = "the replacement names another variable in this document";

/// Whether a proved variable plan refused for want of coverage.
#[must_use]
pub fn refused_for_coverage(refusal: &RenameRefusal) -> bool {
    [UNSELECTED, UNACCOUNTED, UNCONFIRMED].contains(&refusal.reason.as_str())
}

/// The offsets of each word, in source order.
type Words = BTreeSet<(u32, u32)>;

/// A variable as its names relate it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedVariable {
    cell: Cell,
    name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Cell {
    Symbol {
        symbol: Box<SignatureSourceVariableSymbol>,
        /// The frame of an alias that has a name of its own.
        alias_frame: Option<SourceOriginalVariableFrame>,
    },
    Instance(InstanceVariable),
}

impl NamedVariable {
    /// The variable the word at the cursor names.
    #[must_use]
    pub fn at(source: &str, analysis: &AnalysisResult, line: u32, character: u32) -> Option<Self> {
        let ControlFlow::Break(Some(selected)) = select_navigation(
            source,
            analysis,
            line,
            character,
            CallResolution::document_only(),
        ) else {
            return None;
        };
        match selected {
            NavigationVariable::Original(occurrence) => {
                Self::of_symbol(occurrence.symbol().clone())
            }
            NavigationVariable::Named(occurrence) => Self::of_symbol(occurrence.symbol().clone()),
            NavigationVariable::Instance { variable, .. } => Some(Self::of_instance(variable)),
            NavigationVariable::Alias(template) => {
                let symbol = template.target_symbol().clone();
                let local = template.local_name().as_bytes();
                Some(Self {
                    name: String::from_utf8(local.to_vec()).ok()?,
                    cell: Cell::Symbol {
                        alias_frame: (symbol.rename_tail() != Some(local))
                            .then(|| template.original_frame().clone()),
                        symbol: Box::new(symbol),
                    },
                })
            }
            _ => None,
        }
    }

    /// The variable a proved occurrence names.
    #[must_use]
    pub fn of_symbol(symbol: SignatureSourceVariableSymbol) -> Option<Self> {
        Some(Self {
            name: String::from_utf8(symbol.rename_tail()?.to_vec()).ok()?,
            cell: Cell::Symbol {
                symbol: Box::new(symbol),
                alias_frame: None,
            },
        })
    }

    fn of_instance(variable: InstanceVariable) -> Self {
        Self {
            name: variable.name().to_owned(),
            cell: Cell::Instance(variable),
        }
    }

    /// The instance variable of a class that the word at the cursor names.
    #[must_use]
    pub fn instance_at(
        source: &str,
        analysis: &AnalysisResult,
        line: u32,
        character: u32,
    ) -> Option<Self> {
        match instance_navigation(source, analysis, line, character)? {
            NavigationVariable::Instance { variable, .. } => Some(Self::of_instance(variable)),
            _ => None,
        }
    }

    /// Takes in the classes of another document that share an instance
    /// variable, and tells whether there were any.
    pub fn widen(&mut self, source: &str, analysis: &AnalysisResult) -> bool {
        match &mut self.cell {
            Cell::Instance(variable) => variable.widen(source, analysis),
            Cell::Symbol { .. } => false,
        }
    }

    /// Whether other documents can name this variable.
    #[must_use]
    pub const fn is_shared(&self) -> bool {
        match &self.cell {
            Cell::Symbol {
                symbol,
                alias_frame,
            } => alias_frame.is_none() && symbol.is_namespace(),
            Cell::Instance(_) => true,
        }
    }

    /// The namespace variable this is, if it is one.
    fn namespace_key(&self) -> Option<String> {
        match &self.cell {
            Cell::Symbol { symbol, .. } if self.is_shared() => symbol.checked_c_namespace_key(),
            _ => None,
        }
    }

    fn renamed(&self, new_name: &str) -> Option<Self> {
        let cell = match &self.cell {
            Cell::Symbol {
                symbol,
                alias_frame,
            } => Cell::Symbol {
                symbol: if alias_frame.is_some() {
                    symbol.clone()
                } else {
                    Box::new(symbol.renamed(new_name.as_bytes())?)
                },
                alias_frame: alias_frame.clone(),
            },
            Cell::Instance(variable) => Cell::Instance(variable.renamed(new_name)),
        };
        Some(Self {
            cell,
            name: new_name.to_owned(),
        })
    }

    /// The simple name in every word of `source` that names the variable, or
    /// the word whose spelling hides it.
    fn words(&self, source: &str, analysis: &AnalysisResult) -> Result<Words, Span> {
        let tail = |span| written_tail(source, span, &self.name).ok_or(span);
        let (symbol, alias_frame) = match &self.cell {
            Cell::Symbol {
                symbol,
                alias_frame,
            } => (symbol.as_ref(), alias_frame),
            Cell::Instance(variable) => {
                let words = variable.words(source, analysis);
                return words.into_iter().map(tail).collect();
            }
        };
        let aliases = analysis
            .body_lexer_config
            .and_then(|config| {
                analysis.original_variable_alias_templates_in_source(
                    &SourceImage::document(source),
                    config,
                )
            })
            .unwrap_or_default();
        let aliases = aliases.iter().filter(|template| {
            template.target_symbol() == symbol
                && template.local_name().as_bytes() == self.name.as_bytes()
                && alias_frame
                    .as_ref()
                    .is_none_or(|frame| template.original_frame() == frame)
        });
        reference_spans(analysis, symbol, true)
            .into_iter()
            .filter(|_| alias_frame.is_none())
            .chain(aliases.map(OriginalVariableAliasTemplate::span))
            .map(tail)
            .collect()
    }

    /// The word at `cursor` that a rename would edit.
    #[must_use]
    pub fn word_at(&self, source: &str, analysis: &AnalysisResult, cursor: u32) -> Option<Span> {
        self.words(source, analysis)
            .ok()?
            .into_iter()
            .find(|&(start, end)| start <= cursor && cursor <= end)
            .map(|(start, end)| Span::new(start, end))
    }

    /// The edits that rename the variable in one document.
    ///
    /// # Errors
    /// Refuses when some word of the document may name the variable and
    /// navigation does not relate it, or when the renamed source relates other
    /// words than the edited ones.
    pub fn edits(
        &self,
        source: &str,
        analysis: &AnalysisResult,
        new_name: &str,
        analyse: &dyn Fn(&str, &ResolvedAnalysisInput) -> AnalysisResult,
    ) -> Result<Vec<TextEdit>, RenameRefusal> {
        let index = LineIndex::new(source);
        let refuse = |reason: String, span: Option<Span>| RenameRefusal {
            reason,
            range: span.map(|span| span_to_range(source, &index, span)),
        };
        let words = self.words(source, analysis).map_err(|span| {
            refuse(
                format!(
                    "`{}` is spelled in a form this rename cannot edit",
                    self.name
                ),
                Some(span),
            )
        })?;
        if let Some(cell) = self.namespace_key()
            && let Some(profile) = analysis.resolved_profile()
            && let Some(hazard) = crate::rename_safety::namespace_variable_rename_hazard(
                source, profile, analysis, &cell, &index,
            )
        {
            return Err(hazard);
        }
        if let Some(span) = self.caller_frame_word(source, analysis, &words) {
            return Err(refuse(
                format!(
                    "`{}` may be read here through the caller's frame",
                    self.name
                ),
                Some(span),
            ));
        }
        if let Some(span) = self.unrelated_mention(source, analysis, &words) {
            return Err(refuse(
                format!(
                    "this word may name `{}`, and the rename cannot tell",
                    self.name
                ),
                Some(span),
            ));
        }
        if words.is_empty() || self.name == new_name {
            return Ok(Vec::new());
        }
        let renamed = self.renamed(new_name).ok_or_else(|| {
            refuse(
                "the replacement must remain one unqualified name".to_owned(),
                None,
            )
        })?;
        if !renamed
            .words(source, analysis)
            .is_ok_and(|taken| taken.is_empty())
        {
            return Err(refuse(TAKEN.to_owned(), None));
        }
        let taken = match &self.cell {
            Cell::Symbol { symbol, .. } => {
                name_is_taken(source, analysis, symbol, &words, new_name)
            }
            Cell::Instance(_) => local_is_taken(source, analysis, &words, new_name),
        };
        if taken {
            return Err(refuse(TAKEN.to_owned(), None));
        }
        if !renamed.reads_back(source, analysis, &words, analyse) {
            return Err(refuse(
                format!("a variable named `{new_name}` would not reach the same places"),
                None,
            ));
        }
        Ok(words
            .iter()
            .map(|&(start, end)| {
                let plain = source[..start as usize].ends_with('$');
                TextEdit {
                    range: span_to_range(source, &index, Span::new(start - u32::from(plain), end)),
                    new_text: format!("{}{new_name}", if plain { "$" } else { "" }),
                }
            })
            .collect())
    }

    /// Whether the source with `words` replaced by this variable's name
    /// relates exactly those words to it.
    fn reads_back(
        &self,
        source: &str,
        analysis: &AnalysisResult,
        words: &Words,
        analyse: &dyn Fn(&str, &ResolvedAnalysisInput) -> AnalysisResult,
    ) -> bool {
        let Some(input) = analysis.resolved_input.as_ref() else {
            return false;
        };
        let mut after = String::with_capacity(source.len());
        let mut expected = BTreeSet::new();
        let mut copied = 0;
        for &(from, to) in words {
            after.push_str(&source[copied..from as usize]);
            let start = after.len();
            after.push_str(&self.name);
            let (Ok(start), Ok(end)) = (u32::try_from(start), u32::try_from(after.len())) else {
                return false;
            };
            expected.insert((start, end));
            copied = to as usize;
        }
        after.push_str(&source[copied..]);
        let analysis = analyse(&after, input);
        let Some(&(first, _)) = expected.first() else {
            return false;
        };
        let position = LineIndex::new(&after).position_at_utf16(first, &after);
        // The edits move offsets, so a frame is read again in the new source.
        let found = if self.is_shared() {
            Some(self.clone())
        } else {
            Self::at(&after, &analysis, position.line, position.character.get())
                .filter(|found| found.name == self.name)
        };
        found.is_some_and(|found| found.words(&after, &analysis) == Ok(expected))
    }

    /// The word that names this variable, or one like it, from a procedure it
    /// may call: the `dir` of `upvar 1 dir d`. What the caller's frame holds
    /// under the name, a local or a linked variable, is found at run time, so
    /// the word would name nothing after the rename.
    #[must_use]
    pub fn caller_frame_use(&self, source: &str, analysis: &AnalysisResult) -> Option<Span> {
        self.caller_frame_word(source, analysis, &Words::default())
    }

    /// [`Self::caller_frame_use`], but for the words the rename edits.
    fn caller_frame_word(
        &self,
        source: &str,
        analysis: &AnalysisResult,
        edited: &Words,
    ) -> Option<Span> {
        let context = analysis.resolved_input.as_ref()?.context_registry();
        let mut found = None;
        visit_analysis_executable_commands(source, analysis, &mut |command, _, _| {
            let cells = source_registry_words(source, analysis, command)
                .and_then(|words| {
                    words.with_source_schema(&context, |schema| {
                        schema
                            .frame_effect()
                            .is_some_and(|(level, _)| {
                                !matches!(level, FrameLevel::Relative(0) | FrameLevel::Absolute(_))
                            })
                            .then(|| words.written_argument_roles())
                    })
                })
                .flatten()
                .unwrap_or_default();
            found = cells
                .into_iter()
                .filter(|&(_, role)| role == ArgRole::VarCell)
                .filter_map(|(index, _)| command.argv.get(index + 1))
                .map(|word| word.span)
                .find(|span| {
                    written_tail(source, *span, &self.name).is_some_and(|tail| {
                        !source[..tail.0 as usize].ends_with(['$', ':']) && !edited.contains(&tail)
                    })
                });
            found.is_some()
        });
        found
    }

    /// A word that may name this variable although navigation relates it to no
    /// variable at all.
    fn unrelated_mention(
        &self,
        source: &str,
        analysis: &AnalysisResult,
        words: &Words,
    ) -> Option<Span> {
        let config = analysis.body_lexer_config?;
        let templates = analysis
            .original_variable_alias_templates_in_source(&SourceImage::document(source), config)
            .unwrap_or_default();
        let related: Vec<Span> = analysis
            .original_variable_symbols
            .iter()
            .map(SignatureSourceVariableOccurrence::span)
            .chain(
                named_occurrences(analysis)
                    .iter()
                    .map(SignatureSourceVariableOccurrence::span),
            )
            .chain(templates.iter().map(OriginalVariableAliasTemplate::span))
            .chain(words.iter().map(|&(start, end)| Span::new(start, end)))
            .collect();
        let known = |at: u32| {
            related
                .iter()
                .any(|span| span.start() <= at && at < span.end())
        };
        let mut frames: BTreeSet<_> = words
            .iter()
            .map(|&(start, _)| source_frame_extent(analysis, start))
            .collect();
        if !self.is_shared() {
            frames.extend(formal_frames(analysis, words.iter().copied()).map(Some));
        }
        if matches!(self.cell, Cell::Instance(_)) {
            // A class definition's own word is in no frame.
            frames.remove(&None);
        }
        let unread = match &self.cell {
            Cell::Instance(variable) => variable.unread_bodies(analysis),
            Cell::Symbol { .. } => Vec::new(),
        };
        for (at, _) in source.match_indices(self.name.as_str()) {
            let (before, after) = (&source[..at], &source[at + self.name.len()..]);
            let line = before.rsplit('\n').next().unwrap_or(before).trim_start();
            let Ok(start) = u32::try_from(at) else {
                break;
            };
            if line.starts_with('#') || known(start) || after.starts_with(is_name_character) {
                continue;
            }
            let read = before.ends_with('$') || before.ends_with("${");
            let whole = !before.ends_with(is_name_character);
            if whole
                && unread
                    .iter()
                    .any(|body| body.start() <= start && start < body.end())
                || read && frames.contains(&source_frame_extent(analysis, start))
                || naming::ends_with_separator(before.as_bytes())
                    && self.is_shared()
                    && self.is_qualified_mention(before, after)
            {
                return Some(Span::new(
                    start,
                    start + u32::try_from(self.name.len()).ok()?,
                ));
            }
        }
        if let Cell::Instance(variable) = &self.cell {
            frames.extend(variable.body_extents(analysis).into_iter().map(Some));
        }
        self.name_passed_or_computed(source, analysis, &known, &frames)
    }

    /// Whether the text around a qualified spelling writes this variable's
    /// namespace and is not a command.
    fn is_qualified_mention(&self, before: &str, after: &str) -> bool {
        let start = before
            .rfind(|c: char| !is_name_character(c) && c != ':')
            .map_or(before, |end| &before[end..]);
        if matches!(self.cell, Cell::Instance(_)) {
            // An object's namespace is only ever computed.
            return start.starts_with(['$', '}', ']']);
        }
        let Some(key) = self.namespace_key() else {
            return true;
        };
        let written = start.trim_start_matches(|c: char| !is_name_character(c) && c != ':');
        let holder = key.strip_suffix(self.name.as_str()).unwrap_or(&key);
        let written = naming::without_leading_colons(written);
        !naming::is_absolute(after)
            && !written.is_empty()
            && naming::without_leading_colons(holder).ends_with(written)
    }

    /// A literal name handed to a command whose arguments nothing describes,
    /// or a computed name, in a frame that holds the variable.
    fn name_passed_or_computed(
        &self,
        source: &str,
        analysis: &AnalysisResult,
        known: &dyn Fn(u32) -> bool,
        frames: &BTreeSet<Option<(u32, u32)>>,
    ) -> Option<Span> {
        let context = analysis.resolved_input.as_ref()?.context_registry();
        let mut found = None;
        visit_analysis_executable_commands(source, analysis, &mut |command, _, _| {
            if !frames.contains(&source_frame_extent(analysis, command.span.start())) {
                return false;
            }
            let roles = source_registry_words(source, analysis, command).and_then(|words| {
                words
                    .with_source_schema(&context, |schema| {
                        // A cell of another frame is not this variable.
                        let here = schema.frame_effect().is_some_and(|(level, _)| {
                            matches!(level, FrameLevel::Relative(0) | FrameLevel::Dynamic)
                        });
                        words.roles()?;
                        let mut roles = words.written_argument_roles();
                        roles.retain(|&(_, role)| here || role != ArgRole::VarCell);
                        Some(roles)
                    })
                    .flatten()
            });
            found = command
                .argv
                .iter()
                .skip(1)
                .enumerate()
                .find_map(|(index, word)| {
                    let text = source.get(word.span.as_range())?;
                    let hazard = match &roles {
                        Some(roles) => {
                            !self.is_shared()
                                && text.starts_with(['$', '['])
                                && roles.iter().any(|&(at, role)| {
                                    at == index
                                        && matches!(
                                            role,
                                            ArgRole::VarRead | ArgRole::VarWrite | ArgRole::VarCell
                                        )
                                })
                        }
                        None => {
                            text.trim_matches(['{', '"']) == self.name && !known(word.span.start())
                        }
                    };
                    hazard.then_some(word.span)
                });
            found.is_some()
        });
        found
    }
}

/// Whether a local frame that holds one of `words` has another variable whose
/// name is `new_name`.
#[must_use]
pub fn name_is_taken(
    source: &str,
    analysis: &AnalysisResult,
    symbol: &SignatureSourceVariableSymbol,
    words: &BTreeSet<(u32, u32)>,
    new_name: &str,
) -> bool {
    let formals = words.iter().copied().filter(|_| !symbol.is_namespace());
    frames_hold(source, analysis, words, formals, new_name)
}

/// Whether a method body that holds one of `words` has a local named
/// `new_name`.
fn local_is_taken(source: &str, analysis: &AnalysisResult, words: &Words, new_name: &str) -> bool {
    frames_hold(source, analysis, words, std::iter::empty(), new_name)
}

fn frames_hold(
    source: &str,
    analysis: &AnalysisResult,
    words: &Words,
    formals: impl Iterator<Item = (u32, u32)>,
    new_name: &str,
) -> bool {
    let frames: BTreeSet<_> = words
        .iter()
        .filter_map(|&(start, _)| source_frame_extent(analysis, start))
        .chain(formal_frames(analysis, formals))
        .collect();
    if frames.is_empty() {
        return false;
    }
    let aliases = analysis
        .body_lexer_config
        .and_then(|config| {
            analysis
                .original_variable_alias_templates_in_source(&SourceImage::document(source), config)
        })
        .unwrap_or_default();
    let named = named_occurrences(analysis);
    analysis
        .original_variable_symbols
        .iter()
        .chain(&named)
        .filter(|occurrence| {
            !occurrence.symbol().is_namespace()
                && occurrence.symbol().rename_tail() == Some(new_name.as_bytes())
        })
        .map(SignatureSourceVariableOccurrence::span)
        .chain(
            aliases
                .iter()
                .filter(|template| template.local_name().as_bytes() == new_name.as_bytes())
                .map(OriginalVariableAliasTemplate::span),
        )
        .any(|span| {
            source_frame_extent(analysis, span.start())
                .into_iter()
                .chain(formal_frames(
                    analysis,
                    std::iter::once((span.start(), span.end())),
                ))
                .any(|frame| frames.contains(&frame))
        })
}

/// The frames of the words that are formals: a formal is written before the
/// body its frame spans.
fn formal_frames(
    analysis: &AnalysisResult,
    words: impl Iterator<Item = (u32, u32)>,
) -> impl Iterator<Item = (u32, u32)> {
    words
        .filter(|&(start, _)| source_frame_extent(analysis, start).is_none())
        .filter_map(|(_, end)| next_frame(analysis, end))
}

/// The frame whose body is the first to start after `offset`.
fn next_frame(analysis: &AnalysisResult, offset: u32) -> Option<(u32, u32)> {
    analysis
        .all_procs
        .values()
        .map(|procedure| procedure.body_span)
        .chain(
            analysis
                .all_classes
                .values()
                .flat_map(|class| class.methods.values().chain(class.class_methods.values()))
                .map(|method| method.body_span),
        )
        .map(|body| (body.start(), body.end()))
        .filter(|&(start, _)| offset <= start)
        .min()
}

const fn is_name_character(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || !c.is_ascii()
}

/// `name` as the simple name of the variable word written at `span`.
fn written_tail(source: &str, span: Span, name: &str) -> Option<(u32, u32)> {
    let text = source.get(span.as_range())?;
    let root = text.split_once('(').map_or(text, |(root, _)| root);
    let root = root.trim_end_matches(['}', '"']);
    let before = root.strip_suffix(name)?;
    (before.is_empty() || before.ends_with([':', '$', '{', '"'])).then(|| {
        let start = span.start() + u32::try_from(before.len()).unwrap_or(0);
        (start, start + u32::try_from(name.len()).unwrap_or(0))
    })
}
