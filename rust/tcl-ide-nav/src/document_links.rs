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

//! Document-links provider.
//!
//! Detects `source <path>` invocations in the document and
//! surfaces each path argument as a clickable link.  When a
//! `workspace_root` is provided, relative paths resolve
//! against it; absolute paths surface as-is.
//!
//! Limitations:
//!
//! * `package require <pkg>` resolution — needs a package
//!   index (Tcl's `auto_path` / pkgIndex.tcl scan) — is not
//!   done.
//! * Native links use the complete current analysis, selected Registry source
//!   handler and exact original effective path value. Unavailable values and
//!   filesystem units decline. The logical compatibility path resolves through
//!   the **source graph's own**
//!   path evaluator
//!   ([`tcl_diagnostics::auto_path_eval::evaluate_auto_path_expr`]) — the
//!   `[file dirname [info script]]` / `[file join …]` idioms — plus the
//!   shared single-assignment `set` constant map
//!   ([`tcl_diagnostics::auto_path_eval::constant_path_vars`]), which folds
//!   chains, so a directory reached through an intermediate resolves as
//!   readily as a direct one.  Anything outside that subset produces
//!   **no link at all**:
//!   a `source` argument whose reconstructed text still carries `$` or
//!   `[` is never treated as a literal path — doing so percent-encodes the
//!   raw Tcl text into a syntactically valid but semantically bogus
//!   `file://` URI.
//! * Workspace-folder enumeration that lets a `source` link
//!   resolve across multiple roots is not done; the single
//!   `workspace_root` parameter is sufficient for the
//!   common single-root case.
//!
//! A resolved target is only half the link: the **range** it is offered on
//! must not span code.  A link is painted as one flat run, so a range
//! covering a whole `[file join $dir x.tcl]` hides every token boundary
//! inside it and the substitution stops looking like the command sequence
//! it is.  [`link_anchor_with_config`] is the rule — a literal word links
//! whole, a substitution links on its trailing literal word alone — and
//! `tests/e2e/semantic_tokens.rs` pins the invariant it exists to keep: no
//! link range covers more than one semantic token.
//!
//! Also handled:
//!
//! * Tilde expansion (`~/path/to/file`) — via the
//!   `home` argument plumbed in by the server from the env.
//! * Literal `[file join a b c]` — recognised when every
//!   sub-arg is a simple bareword / quoted string; the joined
//!   path resolves against `workspace_root` like any other
//!   relative arg.
//! * A spec pack's `include NAME` row — see [`pack_include_links`].

use tcl_diagnostics::auto_path_eval::carries_substitution;
use tcl_lexer::{LineIndex, Token, TokenType};
use tcl_registry::definer::DefinerFamily;
use tcl_source::segment::segment_commands_with_offset_and_config;

/// One link in a document — target URI plus the source range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentLink {
    /// Source-range start line.
    pub start_line: u32,
    /// Source-range start character.
    pub start_character: u32,
    /// Source-range end line.
    pub end_line: u32,
    /// Source-range end character.
    pub end_character: u32,
    /// Target URI string.  Empty when the link has no navigable target
    /// (e.g. a `package require` whose package isn't on disk) — the
    /// `tooltip` still surfaces.
    pub target: String,
    /// Hover tooltip (the raw path / package name).  `None` for links
    /// with no extra text.
    pub tooltip: Option<String>,
}

/// Everything a link needs to turn a `source` argument into a filesystem
/// path: where relative paths anchor, what `~` expands to, and what the
/// document's own `[info script]` would answer.
///
/// A struct rather than three more positional parameters so adding the next
/// contextual fact doesn't change every call site (and doesn't trip
/// `clippy::too_many_arguments`).
#[derive(Debug, Clone, Copy, Default)]
pub struct LinkContext<'a> {
    /// The document's **imported** path constants — values source-graph
    /// ancestors establish before it runs
    /// (`WorkspaceIndex::imported_path_constants_for`).  `None`
    /// means no import view is available (single-file callers), which only
    /// costs coverage, never correctness.
    pub imported_constants: Option<&'a tcl_diagnostics::auto_path_eval::FoldedPathConstants>,
    /// Directory relative paths resolve against — typically the document's
    /// own enclosing directory.  `None` leaves relative paths unresolvable,
    /// so only absolute ones produce links.
    pub workspace_root: Option<&'a str>,
    /// `$HOME`, for `~/…` expansion.  `None` leaves `~` paths unresolved.
    pub home: Option<&'a str>,
    /// The document's own filesystem path — what `[info script]` answers
    /// while it is being sourced.  `None` makes every `[info script]`-based
    /// computed path abstain rather than guess.
    pub script_path: Option<&'a str>,
}

/// Readonly path/package links from the complete current analysis source and
/// full configuration. Registry handler advice and exact original effective
/// operands remain independent of filesystem availability or file execution.
/// Known shadowed commands, unavailable values and stale images produce no
/// links. Native paths never use the logical String path evaluator. Hosted
/// paths use their independently selected source templates and supported
/// source units, without borrowing a native loader or filesystem recipe.
#[must_use]
pub fn document_links_from_analysis(
    source: &str,
    analysis: &tcl_diagnostics::analyser::AnalysisResult,
    ctx: &LinkContext<'_>,
) -> Vec<DocumentLink> {
    let Some(config) = analysis.body_lexer_config else {
        return Vec::new();
    };
    if !analysis.matches_original_source_image(&tcl_lexer::SourceImage::document(source), config) {
        return Vec::new();
    }
    if analysis.resolved_profile().is_none() {
        return Vec::new();
    }
    if analysis.allows_lexical_declaration_advice() {
        return lexical_document_links_in_context(source, analysis, ctx);
    }
    let line_index = LineIndex::new(source);
    let Some(registry) = analysis.resolved_registry() else {
        return Vec::new();
    };
    let mut links = pack_include_links(source, registry, config, &line_index, ctx.script_path);
    let selection = OriginalLinkSelection {
        source,
        analysis,
        ctx,
        line_index: &line_index,
    };
    if analysis.has_original_vendor_source_names() {
        links.extend(selection.vendor_links());
    } else if let Some(commands) =
        tcl_ide_model::original_invocation::registry_commands_in_source(source, analysis)
    {
        links.extend(
            commands
                .into_iter()
                .filter_map(|(_, words)| selection.navigation_link(&words)),
        );
    }
    links.extend(
        analysis
            .package_requires
            .iter()
            .filter_map(|requirement| selection.package_link(requirement)),
    );
    links.sort_by_key(|link| {
        (
            link.start_line,
            link.start_character,
            link.end_line,
            link.end_character,
        )
    });
    links.dedup();
    links
}

/// [`document_links_from_analysis`], plus a link for each `source` whose
/// computed path the source graph can fold (`$dir/lib.tcl`, `[file join [file
/// dirname [info script]] lib.tcl]`). The editor's answer: the added links are
/// the same path candidates that cross-file navigation follows, not values
/// that the analysis proved.
#[must_use]
pub fn document_links_with_computed_sources(
    source: &str,
    analysis: &tcl_diagnostics::analyser::AnalysisResult,
    ctx: &LinkContext<'_>,
) -> Vec<DocumentLink> {
    let mut links = document_links_from_analysis(source, analysis, ctx);
    let Some(config) = analysis.body_lexer_config else {
        return links;
    };
    let image = tcl_lexer::SourceImage::document(source);
    if !analysis.matches_original_source_image(&image, config) {
        return links;
    }
    let Some(realm) = analysis.retained_command_realm() else {
        return links;
    };
    let no_imports = tcl_diagnostics::auto_path_eval::FoldedPathConstants::default();
    let constants = tcl_diagnostics::auto_path_eval::fold_constant_assignments_with_imports(
        &analysis.path_constant_assignments,
        ctx.script_path,
        ctx.imported_constants.unwrap_or(&no_imports),
    )
    .assuming_unread_commands_keep_values();
    let line_index = LineIndex::new(source);
    let computed: Vec<_> = analysis
        .source_targets
        .iter()
        .filter(|target| !target.is_literal)
        .filter_map(|target| {
            let expression =
                tcl_diagnostics::auto_path_eval::capture_source_target_path_expression(
                    analysis, target,
                )?;
            let at = target.range.start();
            let path = expression.evaluate(ctx.script_path, &|name| {
                tcl_diagnostics::auto_path_eval::PathConstantLookup::path_constant(
                    &constants.at(at),
                    name,
                )
            })?;
            let uri = resolve_path(&path, ctx.workspace_root, ctx.home)?;
            let (word, _) =
                realm.original_written_word_at_span_in_source(&image, target.range, config)?;
            let anchor = computed_source_anchor(&word)?;
            let start = line_index.position_at_utf16(anchor.start(), source);
            let end = line_index.position_at_utf16(anchor.end(), source);
            Some(DocumentLink {
                start_line: start.line,
                start_character: start.character.get(),
                end_line: end.line,
                end_character: end.character.get(),
                target: uri,
                tooltip: Some(path),
            })
        })
        .collect();
    let position = |link: &DocumentLink| (link.start_line, link.start_character);
    for link in computed {
        if !links.iter().any(|known| position(known) == position(&link)) {
            links.push(link);
        }
    }
    links.sort_by_key(position);
    links
}

/// The part of a computed path to underline: its last literal piece, or the
/// variable when the word is nothing else. A range never covers more than one
/// token, so the word keeps its colours.
fn computed_source_anchor(word: &tcl_lexer::NativeWord) -> Option<tcl_lexer::Span> {
    if tcl_syntax::word_rules::original_static_word_source_bytes(word).is_some() {
        return word.content_span().ok();
    }
    if let Some(inner) = tcl_binding::registry_invocation::source_structure::original_single_source_command_substitution(word) {
        let words = &inner.command().words;
        return (words.len() > 1)
            .then(|| computed_source_anchor(words.last()?))
            .flatten();
    }
    let last = word.tokens().last()?;
    let literal = matches!(last.kind, TokenType::Str | TokenType::Esc);
    (literal || (last.kind == TokenType::Var && word.tokens().len() == 1)).then_some(last.span)
}

struct OriginalLinkSelection<'a> {
    source: &'a str,
    analysis: &'a tcl_diagnostics::analyser::AnalysisResult,
    ctx: &'a LinkContext<'a>,
    line_index: &'a LineIndex,
}
impl OriginalLinkSelection<'_> {
    fn vendor_links(&self) -> Vec<DocumentLink> {
        use tcl_registry::source_navigation::SourceNavigationOperand;
        use tcl_syntax::naming::VendorSourceNamePurpose;
        let mut seen = std::collections::HashSet::new();
        self.analysis
            .original_vendor_source_names()
            .filter_map(|occurrence| {
                let words = occurrence.original_words();
                if words.first()? != occurrence.name_input().original_word()
                    || !seen.insert(occurrence.site().clone())
                {
                    return None;
                }
                let (metadata, _) =
                    tcl_ide_model::original_invocation::selected_vendor_registry_words_at(
                        self.source,
                        self.analysis,
                        words.first()?.span().start(),
                    )?;
                let shape = metadata.shape();
                let (argument, purpose) = match shape.source_navigation_operand()? {
                    SourceNavigationOperand::File { argument } => {
                        (argument, VendorSourceNamePurpose::SourcePath)
                    }
                    SourceNavigationOperand::Package { argument } => {
                        (argument, VendorSourceNamePurpose::PackageName)
                    }
                };
                let word = shape.original_words().get(argument.checked_add(1)?)?;
                let units = tcl_syntax::naming::vendor_source_literal_units(
                    shape.original_head().policy(),
                    word,
                    purpose,
                )?;
                let value = std::str::from_utf8(units).ok()?;
                let (target, tooltip) = match shape.source_navigation_operand()? {
                    SourceNavigationOperand::File { .. } => (
                        resolve_path(value, self.ctx.workspace_root, self.ctx.home)?,
                        format!("Source path candidate: {value}"),
                    ),
                    SourceNavigationOperand::Package { .. } => (
                        String::new(),
                        format!("Package requirement candidate: {value}"),
                    ),
                };
                Some(self.link(word.content_span().ok()?, target, tooltip))
            })
            .collect()
    }

    fn source_operands(
        &self,
        words: &tcl_ide_model::original_invocation::OriginalRegistryWords,
    ) -> Option<tcl_native_model::source_file::SourceFileOperands> {
        let context = self.analysis.resolved_input.as_ref()?.context_registry();
        let source_handler = words.with_source_schema(&context, |selected| {
            selected.semantics.analyser_hook == Some(tcl_registry::hooks::AnalyserHookId::Source)
        })?;
        if !source_handler {
            return None;
        }
        let grammar = words.dialect?.source_file_grammar()?;
        let selection = grammar.select_original(
            words.arguments.len(),
            words
                .arguments
                .first()
                .and_then(|word| word.literal_bytes()),
        );
        let tcl_native_model::source_file::SourceFileSelection::Selected(operands) = selection
        else {
            return None;
        };
        Some(operands)
    }
    fn navigation_link(
        &self,
        words: &tcl_ide_model::original_invocation::OriginalRegistryWords,
    ) -> Option<DocumentLink> {
        if let Some(link) = self.source_link(words) {
            return Some(link);
        }
        let context = self.analysis.resolved_input.as_ref()?.context_registry();
        let argument = match words.with_source_schema(&context, |schema| {
            schema.authored_source_navigation_operand()
        })?? {
            tcl_registry::source_navigation::SourceNavigationOperand::Package { argument } => {
                argument
            }
            tcl_registry::source_navigation::SourceNavigationOperand::File { .. } => return None,
        };
        let operand = words.operands.get(argument)?.as_ref()?;
        let input = operand.input.as_ref()?;
        (words.arguments.get(argument)?.literal_bytes()? == input.bytes()).then_some(())?;
        let name = tcl_registry::native_package::NativePackageNameKey::from_native_units(
            input.bytes(),
            input.policy(),
        );
        let span = match input.original_word_key() {
            Some(key) if operand.word.as_ref() == Some(key.original_word()) => {
                key.original_word().content_span().ok()?
            }
            Some(_) => return None,
            None => operand.span,
        };
        Some(self.link(
            span,
            String::new(),
            format!(
                "package require {}",
                tcl_syntax::native_string::resident_name_label(name.bytes())
            ),
        ))
    }

    fn source_link(
        &self,
        words: &tcl_ide_model::original_invocation::OriginalRegistryWords,
    ) -> Option<DocumentLink> {
        let operands = self.source_operands(words)?;
        let value = words.arguments.get(operands.path_at)?.literal_bytes()?;
        // This is a readonly file candidate. Unrepresentable native filesystem
        // units and zero-terminated path boundaries require a separate owner.
        let path = std::str::from_utf8(value).ok()?;
        if path.contains('\0') {
            return None;
        }
        let target = resolve_path(path, self.ctx.workspace_root, self.ctx.home)?;
        let operand = words.operands.get(operands.path_at)?.as_ref()?;
        let input = operand.input.as_ref()?;
        if input.bytes() != value {
            return None;
        }
        let span = if let Some(key) = input.original_word_key() {
            // The sealed schema already owns this whole original vector and
            // static value; a missing runtime input issuer cannot erase it.
            (operand.word.as_ref() == Some(key.original_word())).then_some(())?;
            key.original_word().content_span().ok()?
        } else {
            let word = operand.word.as_ref()?;
            // An evaluated word has value authority but no replacement Key.
            // Link only a single command substitution's final literal anchor.
            if !tcl_ide_names::original_name_edit::original_input_matches_source(
                self.source,
                self.analysis,
                input,
                operand.span,
            ) || word.tokens().len() != 1
                || word.tokens()[0].kind != TokenType::Cmd
            {
                return None;
            }
            let (start, end) = link_anchor_with_config(
                self.source,
                self.analysis.body_lexer_config?,
                &word.tokens()[0],
            )?;
            tcl_lexer::Span::new(start, end)
        };
        Some(self.link(span, target, path.to_owned()))
    }
    fn package_link(
        &self,
        requirement: &tcl_binding::signature_scan::types::SignaturePackageRequire,
    ) -> Option<DocumentLink> {
        let name = requirement.original_name.as_ref()?;
        let input = name.input();
        let word = input.original_word_key()?.original_word();
        if !tcl_ide_names::original_name_edit::original_input_matches_source(
            self.source,
            self.analysis,
            input,
            word.span(),
        ) {
            return None;
        }
        Some(self.link(
            word.content_span().ok()?,
            String::new(),
            format!(
                "package require {}",
                tcl_syntax::native_string::resident_name_label(name.key().bytes())
            ),
        ))
    }
    fn link(&self, span: tcl_lexer::Span, target: String, tooltip: String) -> DocumentLink {
        let start = self.line_index.position_at_utf16(span.start(), self.source);
        let end = self.line_index.position_at_utf16(span.end(), self.source);
        DocumentLink {
            start_line: start.line,
            start_character: start.character.get(),
            end_line: end.line,
            end_character: end.character.get(),
            target,
            tooltip: Some(tooltip),
        }
    }
}

/// The full-context entry point — the one the server calls, since only it
/// knows the document's own filesystem path (needed to evaluate the
/// `[file dirname [info script]]` idiom).
#[must_use]
fn lexical_document_links_in_context(
    source: &str,
    analysis: &tcl_diagnostics::analyser::AnalysisResult,
    ctx: &LinkContext<'_>,
) -> Vec<DocumentLink> {
    let Some(input) = analysis.resolved_input.as_ref() else {
        return Vec::new();
    };
    let Some(config) = analysis.body_lexer_config else {
        return Vec::new();
    };
    let Some(registry) = analysis.resolved_registry() else {
        return Vec::new();
    };
    let script_path = ctx.script_path;
    let line_index = LineIndex::new(source);
    let mut links = Vec::new();
    // Original single-assignment inventory for the `set dir [file dirname
    // [info script]] … source [file join $dir x.tcl]` idiom, captured once per
    // request and folded at each actual invocation prefix. Chained assignments
    // fold too, so a
    // directory reached through an intermediate resolves, and
    // an import view from the host makes values sourced-in from ancestor
    // documents resolve exactly as they do for navigation.
    let no_imports = tcl_diagnostics::auto_path_eval::FoldedPathConstants::default();
    let Some(assignments) =
        tcl_diagnostics::auto_path_eval::constant_path_assignments_from_analysis(source, analysis)
    else {
        return Vec::new();
    };
    links.extend(pack_include_links(
        source,
        registry,
        config,
        &line_index,
        script_path,
    ));
    let mut commands = segment_commands_with_offset_and_config(source, 0, config);
    for span in assignments.namespace_body_spans() {
        if let Some(body) = source.get(span.start() as usize..span.end() as usize) {
            commands.extend(segment_commands_with_offset_and_config(
                body,
                span.start(),
                config.nested(),
            ));
        }
    }
    commands.sort_by_key(|command| command.span.start());
    for segment in commands {
        let Some(words) = tcl_binding::registry_invocation::source_structure::source_registry_words(
            source, analysis, &segment,
        ) else {
            continue;
        };
        let Some(navigation) = words
            .with_source_schema(input.borrowed_context_registry(), |schema| {
                schema.authored_source_navigation_operand()
            })
            .flatten()
        else {
            continue;
        };
        if let Some(link) = lexical_navigation_link(
            &segment,
            &words,
            navigation,
            &LexicalNavigationInputs {
                source,
                analysis,
                assignments: &assignments,
                imported_constants: ctx.imported_constants.unwrap_or(&no_imports),
                line_index: &line_index,
                link_context: ctx,
            },
        ) {
            links.push(link);
        }
    }
    links
}

struct LexicalNavigationInputs<'a> {
    source: &'a str,
    analysis: &'a tcl_diagnostics::analyser::AnalysisResult,
    assignments: &'a tcl_diagnostics::auto_path_eval::PathConstantAssignments,
    imported_constants: &'a tcl_diagnostics::auto_path_eval::FoldedPathConstants,
    line_index: &'a LineIndex,
    link_context: &'a LinkContext<'a>,
}

fn lexical_navigation_link(
    segment: &tcl_source::segment::SegmentedCommand,
    words: &tcl_binding::registry_invocation::source_structure::OriginalRegistryWords,
    navigation: tcl_registry::source_navigation::SourceNavigationOperand,
    inputs: &LexicalNavigationInputs<'_>,
) -> Option<DocumentLink> {
    // naming.navigation.retained-path-source-inventory
    // docs/design/analysis/name-resolution-proofs/retained-path-source-inventory.md
    use tcl_registry::source_navigation::SourceNavigationOperand;
    let (SourceNavigationOperand::File { argument }
    | SourceNavigationOperand::Package { argument }) = navigation;
    let tcl_binding::registry_invocation::InvocationWordOrigin::Written(written) =
        *words.origins().get(argument + 1)?
    else {
        return None;
    };
    let word = words.operands().get(argument)?.as_ref()?.word()?;
    let token = segment.argv.get(written)?;
    let content = word.content_span().ok()?;
    let config = inputs.analysis.body_lexer_config?;
    let logical = inputs.analysis.allows_lexical_declaration_advice();
    let (target, tooltip, anchor) = match navigation {
        SourceNavigationOperand::Package { .. } => {
            let name =
                std::str::from_utf8(words.arguments().get(argument)?.literal_bytes()?).ok()?;
            (
                String::new(),
                format!("package require {name}"),
                (content.start(), content.end()),
            )
        }
        SourceNavigationOperand::File { .. } => {
            let value = if let Some(bytes) = words.arguments().get(argument)?.literal_bytes() {
                std::str::from_utf8(bytes).ok()?.to_owned()
            } else {
                let expression = tcl_diagnostics::auto_path_eval::capture_source_path_expression(
                    inputs.source,
                    inputs.analysis,
                    word,
                )?;
                // Logical entry constants require the genuine earlier-Written
                // continuity receipt. The independent authored source simulation
                // retains its original typed scope/inventory and grants no
                // current Native value or public Native link.
                let _continuity = if logical {
                    Some(
                        words.original_logical_static_operand_prefix_before(
                            inputs
                                .analysis
                                .resolved_input
                                .as_ref()?
                                .borrowed_context_registry(),
                            argument,
                        )?,
                    )
                } else {
                    None
                };
                // Logical filename evaluation precedes this invocation's own
                // effects. All earlier unknown barriers remain. Authored source
                // simulation keeps its independent complete-inventory fold.
                let prefix = logical.then(|| inputs.assignments.before(segment.span.start()));
                let constants =
                    tcl_diagnostics::auto_path_eval::fold_constant_assignments_with_imports(
                        prefix.as_ref().unwrap_or(inputs.assignments),
                        inputs.link_context.script_path,
                        inputs.imported_constants,
                    );
                expression.evaluate(inputs.link_context.script_path, &|name| {
                    tcl_diagnostics::auto_path_eval::PathConstantLookup::path_constant(
                        &constants.at(segment.span.start()),
                        name,
                    )
                })?
            };
            let target = resolve_path(
                &value,
                inputs.link_context.workspace_root,
                inputs.link_context.home,
            )?;
            (
                target,
                value,
                if logical {
                    original_logical_link_anchor(inputs.source, config, word)?
                } else {
                    link_anchor_with_config(inputs.source, config, token)?
                },
            )
        }
    };
    let start = inputs.line_index.position_at_utf16(anchor.0, inputs.source);
    let end = inputs.line_index.position_at_utf16(anchor.1, inputs.source);
    Some(DocumentLink {
        start_line: start.line,
        start_character: start.character.get(),
        end_line: end.line,
        end_character: end.character.get(),
        target,
        tooltip: Some(tooltip),
    })
}

/// Link geometry from the genuine original operand and shared whole-child
/// owner. Literal sigils inside a static braced/quoted tail remain data; a
/// dynamic, expanded, compound or multi-command tail cannot donate an anchor.
/// Path/schema selection remains independent and precedes this projection.
fn original_logical_link_anchor(
    source: &str,
    config: tcl_lexer::LexerConfig,
    word: &tcl_lexer::NativeWord,
) -> Option<(u32, u32)> {
    // naming.navigation.retained-path-source-inventory
    // docs/design/analysis/name-resolution-proofs/retained-path-source-inventory.md
    if word.image().channel() != tcl_lexer::SourceChannel::Document
        || word.image().bytes() != source.as_bytes()
        || word.config() != config
    {
        return None;
    }
    let span = if tcl_syntax::word_rules::original_static_word_source_bytes(word).is_some() {
        word.content_span().ok()?
    } else {
        let original = tcl_binding::registry_invocation::source_structure::original_single_source_command_substitution(word)?;
        let words = &original.command().words;
        if words.len() < 2 {
            return None;
        }
        let tail = words.last()?;
        let value = tcl_syntax::word_rules::original_static_word_source_bytes(tail)?;
        if value.is_empty() {
            return None;
        }
        tail.content_span().ok()?
    };
    Some((span.start(), span.end()))
}

/// Every `include NAME` row of a spec pack, as a link to the sibling file it
/// names.
///
/// A pack's `include` row is the one statement in the `SpecTcl` vocabulary
/// that names another file, and the link has to land where the *loader* reads
/// if that row is evaluated. The shared `SpecTcl` source facet retains the actual
/// row/name extent and applies the same sibling-path rule as the loader's
/// `IncludeContext::for_file`, without IO, evaluation or an availability claim. The general `source <path>` resolver does
/// both, and `include ~` under it linked to the user's home directory while the
/// loader read a sibling literally named `~`.
///
/// A name carrying path structure gets no link either, because it names no
/// file: `loader::include_name` drops such a row before the resolver is ever
/// asked, so the declarations behind it are not loaded and there is nothing to
/// navigate to.
///
/// The gate is the registry, not the dialect's name: a document whose command
/// surface declares a [`DefinerFamily::SpecTcl`] document grammar *is* a pack,
/// however it reached that surface (the `.tclspec` extension, an editor
/// language id, a `# tcl-dialect:` pin). An ordinary Tcl script that happens to
/// call a proc of its own named `include` has no such grammar and gets no link.
///
/// Only the pack scope is scanned, because that is the only scope a file
/// include is legal in — the loader drops one written anywhere else — and only
/// the two-word file form: `include from SOURCE into TARGET { … }` composes a
/// command surface out of packs already loaded and resolves no file at all.
fn pack_include_links(
    source: &str,
    registry: tcl_registry::facts::FactView<'_>,
    config: tcl_lexer::LexerConfig,
    line_index: &LineIndex,
    script_path: Option<&str>,
) -> Vec<DocumentLink> {
    if registry
        .document_grammar()
        .is_none_or(|grammar| grammar.family != DefinerFamily::SpecTcl)
    {
        return Vec::new();
    }
    let Some(path) = script_path.map(std::path::Path::new) else {
        return Vec::new();
    };
    let mut links = Vec::new();
    for include in tcl_source::spectcl::pack_source_includes(source, config) {
        let Some(path) = include.sibling_path(path) else {
            continue;
        };
        let Some(target) = tcl_source_store::file_uri::from_path(
            &path,
            tcl_source_store::file_uri::FileUriEscaping::PathCharacters,
        ) else {
            continue;
        };
        let anchor = include.name_span();
        let (Ok(start_offset), Ok(end_offset)) =
            (u32::try_from(anchor.start), u32::try_from(anchor.end))
        else {
            continue;
        };
        let start = line_index.position_at_utf16(start_offset, source);
        let end = line_index.position_at_utf16(end_offset, source);
        links.push(DocumentLink {
            start_line: start.line,
            start_character: start.character.get(),
            end_line: end.line,
            end_character: end.character.get(),
            target,
            tooltip: Some(include.name().to_owned()),
        });
    }
    links
}

/// The byte range a `source` link should underline inside its path argument,
/// or `None` when no range can carry the link and the provider must emit none.
///
/// A literal path word *is* the link, so the whole word (past any opening
/// delimiter) is the range.  A computed one — `source [file join $dir x.tcl]`
/// — is not: it is a command sequence with highlighting of its own, and an
/// editor paints a link range in one flat link colour plus an underline.
/// Spanning the whole substitution therefore erases that highlighting —
/// `file`, `join`, `$currentDir`, and the
/// file name all collapsing into one link-coloured run — and it also asserts
/// something untrue, that the *code* is the link rather than the file it
/// names.
///
/// So a substitution anchors on its **last** word, and only when that word is
/// a plain literal: the file name, which is both the part a reader clicks and
/// the only part that survives evaluation as itself.  Every idiom this
/// provider resolves ends in one — `[file join $dir x.tcl]`, `[file join
/// [file dirname [info script]] util.tcl]`, `[file join lib helper.tcl]`.
///
/// Strictly the *last* word, never the last literal one: scanning backwards
/// for any literal makes `[file join $dir $name]` anchor on the subcommand
/// word `join`, underlining a piece of the call rather than a path.  A
/// substitution whose last word is not a literal yields `None` and so no link
/// at all, the same abstention the unresolvable paths take — a missing link
/// costs a click, a link over code costs the highlighting of the whole line.
///
/// A single-word substitution (`[pwd]`) has only its command name to offer
/// and so abstains too, hence the `1..` lower bound.
fn link_anchor_with_config(
    source: &str,
    config: tcl_lexer::LexerConfig,
    arg: &Token,
) -> Option<(u32, u32)> {
    let content_start = arg.span.start() + u32::from(arg.content_offset);
    if arg.kind != TokenType::Cmd {
        return Some((content_start, arg.span.end()));
    }
    // A `Cmd` token's span runs from the `[` to the closing `]`, and
    // `content_offset` steps past the `[`, so this slice is exactly the
    // substitution's inner text — byte-identical to `source` at
    // `content_start`, which is what makes rebasing the inner spans truthful.
    let inner = source.get(content_start as usize..arg.span.end() as usize)?;
    let seg =
        segment_commands_with_offset_and_config(inner, content_start, config.nested()).pop()?;
    let last = seg.texts.len().checked_sub(1).filter(|i| *i >= 1)?;
    let text = seg.texts.get(last)?;
    if text.is_empty()
        || carries_substitution(text)
        || seg.single_token_word.get(last) != Some(&true)
    {
        return None;
    }
    let tok = seg.argv.get(last)?;
    Some((
        tok.span.start() + u32::from(tok.content_offset),
        tok.span.end(),
    ))
}

/// The shared host navigation policy owns base/home resolution and URI encoding.
/// This remains independent of source-role selection and `SpecTcl` sibling links.
fn resolve_path(path: &str, workspace_root: Option<&str>, home: Option<&str>) -> Option<String> {
    tcl_source_store::file_uri::document_link_target(
        path,
        workspace_root.map(std::path::Path::new),
        home.map(std::path::Path::new),
    )
}
