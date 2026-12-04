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

//! `textDocument/declaration` — jump to a variable's `global` /
//! `variable` / `upvar` *declaration* site.
//!
//! Go-to-declaration differs from go-to-definition: for a
//! `$var` reference it looks for the scoping statement that *declares*
//! the name in a visible scope (`global x`, `variable x ?val?`,
//! `upvar ?lvl? other x`, `namespace upvar ns other x`), respecting
//! lexical visibility.  When the cursor is not on a variable, or no
//! declaration is found, it falls back to plain go-to-definition.
//!
//! Declared names and body positions come from the shared original
//! declaration-layout owner, with retained dialect, alias prefix and source
//! origins. This navigation projection supplies no executed alias facts.
//! Visibility comes from the current Logical source scope joined to genuine
//! original body geometry. Unavailable scope/body correspondence withholds the
//! scan; explicit document visibility remains distinct from an empty body list.

use tcl_compiler::analyser::AnalysisResult;
use tcl_lexer::{LexerConfig, LineIndex, Span};
use tcl_registry::facts::FactView;

/// Recursion depth guard for nested body walks — a defensive stack-overflow
/// bound, kept at or above the compiler analyser's own `MAX_BODY_DEPTH` so
/// deeply (but validly) nested code keeps full go-to-declaration support.
/// Real source never nests anywhere near this.
///
/// The compiler derives its own number from a stack budget and lands well
/// below this one, so a body tree this walk receives from the analyser
/// cannot reach here at all. The bound is defence-in-depth against a tree
/// built or received some other way — the same role
/// `document_symbols`' `MAX_SCOPE_WALK_DEPTH` plays.
const MAX_BODY_DEPTH: tcl_core_types::RecursionLimit = tcl_core_types::RecursionLimit(256);

use crate::definition::definition;
use tcl_ide_model::original_context::CurrentSourcePosition;
use tcl_ide_model::positions::{LspRange, span_to_range};
use tcl_ide_names::variable_queries::{SourceScopeBodySpans, scope_body_spans_at};

/// Compute "go-to-declaration" locations for the symbol at the cursor.
#[must_use]
pub fn declaration(
    source: &str,
    line: u32,
    character: u32,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    registry: FactView<'_>,
) -> Vec<LspRange> {
    let Some(position) = CurrentSourcePosition::capture(source, analysis, line, character) else {
        return Vec::new();
    };
    // A readonly alias template owns the written declaration even when the
    // independent physical-cell occurrence cannot acquire an executed link.
    if let Some(span) = tcl_ide_names::variable_symbol::alias_declaration_at_position(
        source, analysis, line, character,
    ) {
        return vec![span_to_range(source, &LineIndex::new(source), span)];
    }
    if let std::ops::ControlFlow::Break(selected) =
        tcl_ide_names::variable_symbol::select(source, analysis, line, character)
    {
        let Some(selected) = selected else {
            return vec![];
        };
        if let Some(span) = selected.original_alias_declaration_span() {
            return vec![span_to_range(source, &LineIndex::new(source), span)];
        }
        return definition(source, line, character, analysis);
    }
    // Original navigation consumes the sealed variable/caller templates in
    // definition. Missing original roots cannot select a fresh lexical scan.
    if !analysis.allows_lexical_declaration_advice() {
        return definition(source, line, character, analysis);
    }
    // Only a `$var` reference has a distinct declaration site; every
    // other symbol resolves through plain go-to-definition.
    let line_index = LineIndex::new(source);
    let cursor = position.offset();
    let Some(var_name) = tcl_ide_names::variable_queries::substituting_var_at_position(
        source, analysis, line, character, cursor,
    ) else {
        return definition(source, line, character, analysis);
    };
    // The original syntax label enters the shared lexical frame/cell
    // projection unchanged. Qualification cannot turn a global reference
    // into a same-spelled local alias.
    let Some(variable) =
        tcl_ide_names::variable_queries::lookup_var_read_at(analysis, source, cursor, &var_name)
    else {
        return definition(source, line, character, analysis);
    };
    let Some(mut related) = tcl_ide_names::variable_symbol::linked_var_reference_spans(
        source, analysis, variable, cursor,
    ) else {
        return Vec::new();
    };
    related.push(variable.definition_span);

    let Some(visibility) = scope_body_spans_at(&position) else {
        return Vec::new();
    };
    let (visible, regions) = match visibility {
        SourceScopeBodySpans::Document(document) => (Vec::new(), vec![document]),
        SourceScopeBodySpans::Bodies(bodies) => (bodies.clone(), bodies),
    };

    // The document's proven command-identity facts, so a scoping statement is
    // recognised by the command a head *is* rather than the one it is spelled
    // as.  Empty — and lookup-free — unless the document binds
    // something.
    let Some(config) = analysis.body_lexer_config else {
        return Vec::new();
    };
    let Some(identities) = analysis.retained_command_realm() else {
        return Vec::new();
    };
    let Some(actual_registry) = analysis.resolved_registry() else {
        return Vec::new();
    };
    if registry.snapshot().semantic_key() != actual_registry.snapshot().semantic_key()
        || analysis
            .resolved_profile()
            .is_none_or(|actual| !std::ptr::eq(actual, dialect))
    {
        return Vec::new();
    }
    let scan = DeclScan {
        source,
        config,
        analysis,
        related: &related,
        visible: &visible,
        registry: actual_registry,
        identities,
        cursor,
    };
    let mut found = DeclSpans::default();
    for region in &regions {
        collect_declarations_in_region(&scan, *region, !visible.is_empty(), 0, &mut found);
    }

    if found.spans.is_empty() {
        // No explicit declaration — fall back to the definition site.
        return definition(source, line, character, analysis);
    }
    let mut spans = found.spans;
    spans.sort_by_key(|s| s.start());
    spans
        .into_iter()
        .map(|s| span_to_range(source, &line_index, s))
        .collect()
}

/// Accumulator for declaration spans, de-duplicated by `(start, end)`.
#[derive(Default)]
struct DeclSpans {
    spans: Vec<Span>,
    seen: std::collections::HashSet<(u32, u32)>,
}

impl DeclSpans {
    /// Record `span` unless an identical one was already collected.
    fn push(&mut self, span: Span) {
        if self.seen.insert((span.start(), span.end())) {
            self.spans.push(span);
        }
    }
}

/// The constant context threaded through declaration body recursion.
struct DeclScan<'a> {
    source: &'a str,
    config: LexerConfig,
    analysis: &'a AnalysisResult,
    related: &'a [Span],
    visible: &'a [Span],
    registry: FactView<'a>,
    /// The document's statically proven command-identity facts
    /// ([`tcl_compiler::realm`]): which registry command each head
    /// spelling really names at each point in the file.  A head whose binding
    /// was provably taken over resolves to nothing, so no scope-alias grammar
    /// and no body recursion is applied to it.
    identities: &'a tcl_compiler::realm::CommandBindingRealm,
    /// The cursor's byte offset. The analyser's scope tree does not model an
    /// `apply` lambda body as its own scope (it has no `proc`/`namespace
    /// eval`-style boundary), so `visible` never reflects it; recursing into
    /// a lambda's body is instead gated directly on whether the cursor sits
    /// inside that specific lambda's span (see the `LambdaLiteral` arm of
    /// [`collect_declarations_in_region`]).
    cursor: u32,
}

/// Scan the commands of `region` for `global` / `variable` / `upvar` /
/// `namespace upvar` statements declaring `scan.target`, recording each
/// matching declaration token span (when visible) into `found`, and
/// recursing into body-role arguments (`proc` / `if` / `foreach` /
/// `while` / `catch` / `namespace eval` … bodies) so declarations nested
/// in control-flow blocks are reached.
fn collect_declarations_in_region(
    scan: &DeclScan<'_>,
    region: Span,
    nested: bool,
    depth: u32,
    found: &mut DeclSpans,
) {
    if MAX_BODY_DEPTH.exceeded(depth) {
        return;
    }
    let commands = original_declaration_region_commands(scan.source, scan.analysis, region, nested);
    collect_declarations_from_commands(scan, &commands, depth, found);
}

fn collect_declarations_from_commands(
    scan: &DeclScan<'_>,
    commands: &[tcl_source::segment::SegmentedCommand],
    depth: u32,
    found: &mut DeclSpans,
) {
    if MAX_BODY_DEPTH.exceeded(depth) {
        return;
    }
    let (source, config, visible, registry) =
        (scan.source, scan.config, scan.visible, scan.registry);
    let identities = scan.identities;
    for cmd in commands {
        if cmd.argv.is_empty() {
            continue;
        }
        let Some(input) = scan.analysis.resolved_input.as_ref() else {
            continue;
        };
        let Some(words) =
            tcl_compiler::registry_invocation::source_structure::source_registry_words(
                source,
                scan.analysis,
                cmd,
            )
        else {
            continue;
        };
        // Current source selection and availability precede the shared
        // declaration geometry.
        if words
            .with_source_schema(input.borrowed_context_registry(), |_| ())
            .is_none()
        {
            continue;
        }
        // The retained original declaration frame selects unanimous grammar
        // and maps effective alias arguments to their written source tokens.
        let mut tokens = tcl_compiler::command_binding::ir::CommandTokens::from_segmented(
            &tcl_lexer::SourceMap::new(source),
            config,
            cmd,
        );
        identities.stamp_original_tokens(&mut tokens);
        let Some(assistance) = identities.original_declaration_assistance(&tokens, registry) else {
            continue;
        };
        // The owner returns positions among the original post-head arguments.
        let arg_tokens = &cmd.argv[1..];
        // A scoping statement records its declared-name token spans …
        record_declaration_tokens(
            &assistance.declarations,
            arg_tokens,
            scan.related,
            visible,
            found,
        );

        // … and *every* command may carry body-role arguments to recurse
        // into (control-flow blocks, `namespace eval`, `catch`, …).
        for body_idx in assistance.body_arguments {
            if let Some(body_tok) = arg_tokens.get(body_idx) {
                collect_declarations_in_region(scan, body_tok.span, true, depth + 1, found);
            }
        }

        // Lambda bodies already have the shared original list element's
        // content span; they must not be peeled as a second body word.
        //
        // Unlike an `if`/`foreach`/`catch` body, an `apply` body runs in a
        // *fresh* call frame — a `global`/`variable`/`upvar` declared inside
        // it is scoped to that frame alone, never to the frame containing
        // this `apply` call. Descending unconditionally would make such a
        // declaration "visible" to a cursor sitting *outside* the lambda too
        // (`apply {{} {global x}}` inside a proc, followed by an unrelated
        // `puts $x` in the same proc, must not resolve `$x`'s declaration
        // into the lambda). So recurse only
        // when the cursor itself is positioned inside this specific lambda's
        // body — the analyser's scope tree has no `apply`-body scope kind for
        // `scan.visible` to reflect, so the direct span/offset containment
        // check stands in for "the cursor's scope chain includes this frame".
        for lambda_idx in assistance.lambda_arguments {
            if let Some(body_span) = original_lambda_body_at(source, cmd, lambda_idx, config)
                && body_span.start() <= scan.cursor
                && scan.cursor <= body_span.end()
            {
                // The shared lambda owner already returned content geometry.
                let commands = declaration_commands_in_content(source, body_span, config, true);
                collect_declarations_from_commands(scan, &commands, depth + 1, found);
            }
        }
    }
}

/// Select a scope's actual original word before interpreting its contents.
/// Source geometry remains separate from the declaration/frame checks below.
fn original_declaration_body_content(
    source: &str,
    analysis: &AnalysisResult,
    region: Span,
) -> Option<Span> {
    let walk = tcl_ide_model::source_walk::FrameWalk::new(source, analysis)?;
    let mut selected = None;
    let mut unavailable = false;
    tcl_ide_model::executable_regions::visit_analysis_executable_commands(
        source,
        analysis,
        &mut |command, _, _| {
            let Some(words) = walk.native_words(source, command) else {
                return false;
            };
            for word in words {
                if word.group().span != region && word.span() != region {
                    continue;
                }
                let Ok(content) = word.content_span() else {
                    unavailable = true;
                    continue;
                };
                if word.group().expand || selected.is_some_and(|previous| previous != content) {
                    unavailable = true;
                } else {
                    selected = Some(content);
                }
            }
            false
        },
    );
    (!unavailable).then_some(selected).flatten()
}

fn original_declaration_region_commands(
    source: &str,
    analysis: &AnalysisResult,
    region: Span,
    nested: bool,
) -> Vec<tcl_source::segment::SegmentedCommand> {
    let Some(current) =
        tcl_ide_model::original_context::CurrentSourceContext::capture(source, analysis)
    else {
        return Vec::new();
    };
    let content = if nested {
        let Some(content) = original_declaration_body_content(source, analysis, region) else {
            return Vec::new();
        };
        content
    } else {
        if region != Span::new(0, u32::try_from(source.len()).unwrap_or(0)) {
            return Vec::new();
        }
        region
    };
    declaration_commands_in_content(source, content, current.config(), nested)
}

/// A whole document or an independently issued body content extent.
fn declaration_commands_in_content(
    source: &str,
    content: Span,
    config: LexerConfig,
    nested: bool,
) -> Vec<tcl_source::segment::SegmentedCommand> {
    let Some(body) = source.get(content.as_range()) else {
        return Vec::new();
    };
    tcl_source::segment::segment_script_image_with_offset_and_config(
        &tcl_lexer::SourceImage::document(body),
        content.start(),
        if nested { config.nested() } else { config },
    )
    .map_or_default(tcl_source::segment::SegmentedScript::into_editor_commands)
}

fn original_lambda_body_at(
    source: &str,
    command: &tcl_source::segment::SegmentedCommand,
    argument: usize,
    config: LexerConfig,
) -> Option<Span> {
    let plan = tcl_lexer::native_script_words_in(
        tcl_lexer::SourceImage::document(source),
        command.execution_span(source),
        config,
    )
    .ok()?;
    if plan.fatal_tail.is_some() || plan.commands.len() != 1 {
        return None;
    }
    let word = plan.commands.first()?.words.get(argument.checked_add(1)?)?;
    tcl_compiler::lambda_literal::split_original_lambda_literal(word)?.braced_body()
}

/// Record the visible declaration-name token spans for a single
/// scope-alias command (`global` / `variable` / `upvar` /
/// `namespace upvar` / `my variable`) into `found`.  Recognition and the
/// per-form argument grammar come from the shared original declaration
/// assistance, including alias prefixes and selected member positions.
fn record_declaration_tokens(
    declarations: &[tcl_compiler::registry_invocation::DeclarationArgument],
    arg_tokens: &[tcl_lexer::Token],
    related: &[Span],
    visible: &[Span],
    found: &mut DeclSpans,
) {
    for declaration in declarations {
        let Some(tok) = arg_tokens.get(declaration.argument) else {
            continue;
        };
        if !related.contains(&tok.span) {
            continue;
        }
        if !is_visible(tok.span, visible) {
            continue;
        }
        found.push(tok.span);
    }
}

/// A declaration token is visible when it lies within any enclosing
/// scope body span; an empty `visible` set (global scope) admits all.
fn is_visible(span: Span, visible: &[Span]) -> bool {
    visible.is_empty()
        || visible
            .iter()
            .any(|v| v.start() <= span.start() && span.end() <= v.end())
}

#[cfg(test)]
mod tests {
    #[test]
    fn declaration_var_decoration_vectors_preserve_incomplete_braces() {
        use tcl_syntax::naming::{unroot_rooted_key, var_reference};

        for (written, expected) in [
            ("${x}", "x"),
            ("$x", "x"),
            ("$arr(idx)", "arr(idx)"),
            ("$::a:::b", "a:::b"),
            ("$foo:::", "foo:::"),
            ("${x", "{x"),
        ] {
            let name = var_reference(written);
            assert_eq!(unroot_rooted_key(name).unwrap_or(name), expected);
        }
    }
}

#[cfg(test)]
mod original_declaration_region_purpose_tests {
    use tcl_lexer::{BracedVarStyle, LexerConfig, SourceImage};
    use tcl_source::segment::segment_script_image_with_offset_and_config;

    #[test]
    fn declaration_region_grammar_keeps_nested_bom_and_braced_variable_purpose() {
        // naming.source.original-configured-script-completeness
        // docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
        let profile = tcl_dialect::DialectProfile::plain_tcl();
        let config = LexerConfig::for_file_grammar(profile.grammar);
        let source = "\u{feff}global x; if 1 {\u{feff}global x}";
        let body_value = "\u{feff}global x";
        let start = source.rfind(body_value).unwrap();
        let end = start + body_value.len();
        let offset = u32::try_from(start).unwrap();
        let whole =
            segment_script_image_with_offset_and_config(&SourceImage::document(source), 0, config)
                .unwrap();
        assert_eq!(whole.commands[0].name(), "global");
        let nested = segment_script_image_with_offset_and_config(
            &SourceImage::document(&source[start..end]),
            offset,
            config.nested(),
        )
        .unwrap();
        assert_eq!(nested.commands[0].name(), "\u{feff}global");
        assert_eq!(nested.commands[0].argv[0].span.start(), offset);

        for (grammar, expected) in [(config, "global"), (config.nested(), "\u{feff}global")] {
            let region = segment_script_image_with_offset_and_config(
                &SourceImage::document(body_value),
                0,
                grammar,
            )
            .unwrap();
            assert_eq!(region.commands[0].name(), expected);
        }

        let body = SourceImage::document("puts ${a{b}; global x");
        let first_close = LexerConfig {
            braced_var: BracedVarStyle::FirstClose,
            ..config.nested()
        };
        let complete = segment_script_image_with_offset_and_config(&body, 0, first_close).unwrap();
        assert_eq!(complete.commands.len(), 2);
        assert!(complete.fatal_tail.is_none());
        let incomplete = segment_script_image_with_offset_and_config(&body, 0, config.nested())
            .unwrap()
            .into_editor_commands();
        assert!(incomplete[0].is_partial);
    }
}
