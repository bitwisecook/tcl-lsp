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

//! Compile diagnostics for statically known regex operands.

use tcl_cmd_core::regex::{RegexFlags, replacement_references};
use tcl_core_types::DiagCode;
use tcl_dialect::TclVersion;
use tcl_lexer::{ExprToken, ExprTokenType, LexerConfig, Span, Token, TokenType};
use tcl_regex::{
    Anchor, AtomKind, CaptureParticipation, LinearChoiceElement, LinearElement, LinearTerm,
    LiteralBranch, Repetition, RepetitionRisk, RepetitionRiskKind, SyntaxFacts, SyntaxFeatureKind,
};
use tcl_registry::{
    ArgRole, CommandSpec, FormatType, InvocationWord, InvocationWords, ResolvedInvocation, Traits,
    hooks::ReturnTypeHookId,
    option_effect::OptionEffects,
    patterns::PatternType,
    spec::{CaseListSpec, CaseMatchMode},
};

use super::CallWords;
use crate::analyser::irules_event_checks::is_hot_event;
use crate::analyser::state::Analyser;
use crate::analyser::types::{CodeFix, Diagnostic, Severity};
use crate::expr_ast::{BinOp, ExprNode};
use crate::regex_source::{MAX_INSPECT_BYTES, PatternSource, inspect_literal_pattern};
use crate::value_transfer::recorded_word_value;

mod hostname_alias;

#[derive(Clone, Copy)]
enum RegexUse<'a> {
    Command,
    Replacement {
        text: &'a str,
        token: Token,
        written: bool,
    },
    CompileOnly,
    Predicate {
        host_subject: Option<HostValue>,
    },
    IruleOperator {
        host_subject: Option<HostValue>,
        edit: Option<Span>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HostValue {
    /// A host-shaped value whose HTTP authority provenance is unproven.
    Host,
    /// A raw Host value that can include a port and bracketed IPv6.
    Authority,
}

enum HostSubject<'a> {
    Getter(HostValue),
    Scalar(&'a str),
}

impl<'a> RegexUse<'a> {
    fn replacement(
        resolved: &ResolvedInvocation<'_, 'a>,
        tokens: &[Token],
        proven: &[usize],
    ) -> Option<Self> {
        let (index, _) = resolved
            .arg_roles()?
            .into_iter()
            .find(|&(_, role)| role == ArgRole::FormatString)?;
        Some(Self::Replacement {
            text: resolved.words.arguments().literal_at(index)?,
            token: *tokens.get(index)?,
            written: !proven.contains(&index),
        })
    }
}

impl Analyser {
    /// Emit hostname-separator findings for same-event aliases proven by the
    /// CFG/SSA source snapshots. Called from the CFG diagnostics pass so the
    /// proof and the diagnostic use the same compilation unit.
    pub(in crate::analyser) fn emit_irules_hostname_alias_diagnostics(
        &mut self,
        cu: &crate::compilation_unit::CompilationUnit,
    ) {
        hostname_alias::emit(self, cu);
    }

    fn emit_hostname_network_findings(
        &mut self,
        value: &str,
        source: &PatternSource,
        subject: HostValue,
        version: TclVersion,
        flags: RegexFlags,
    ) {
        let Some(Ok(facts)) = inspect_literal_pattern(value, version, flags) else {
            return;
        };
        let model = version.string_character_model();
        for (span, message) in
            network_pattern_findings(value, NetworkPatternScope::Alias(subject), &facts)
        {
            let Some(span) = source.regex_span(value, model, span) else {
                continue;
            };
            self.result.diagnostics.push(Diagnostic::new(
                DiagCode::W316,
                span,
                message,
                Severity::Warning,
            ));
        }
    }
    pub(in crate::analyser) fn emit_regex_command_diagnostics(
        &mut self,
        call: CallWords<'_>,
        proven: &[usize],
        literal_origin: impl Fn(usize) -> Option<Span>,
    ) {
        let CallWords {
            cmd_name: command,
            cmd_tok: head,
            args,
            arg_tokens: tokens,
            arg_single: single,
            arg_expand_in,
            ..
        } = call;
        let expanded = arg_expand_in.get(1..).unwrap_or_default();
        let Some(version) = self.regex_version() else {
            return;
        };
        let Some(registry) = self.registry.clone() else {
            return;
        };
        let Some(spec) = registry.get(command) else {
            return;
        };
        if spec.pattern_type.is_none()
            && spec.pattern_arg_resolver.is_none()
            && spec.case_list.is_none()
        {
            return;
        }
        if super::super::utils::proc_shadows_call(
            &self.result.all_procs,
            &crate::naming::normalise_qualified_name(command),
            head.span.start(),
        ) {
            return;
        }

        let values = self.literal_regex_arguments(args, tokens, single, proven);
        let words = (0..args.len())
            .map(|index| {
                if expanded.get(index) == Some(&true) {
                    InvocationWord::Expanded
                } else {
                    values
                        .get(index)
                        .and_then(Option::as_deref)
                        .map_or(InvocationWord::Dynamic, InvocationWord::Literal)
                }
            })
            .collect::<Vec<_>>();
        let context = self.context.clone();
        let Some(resolved) = tcl_registry::model::resolve_invocation_words_in_context(
            &registry,
            context
                .as_deref()
                .map(tcl_registry::model::ContextRegistry::context),
            InvocationWords::structured(InvocationWord::Literal(command), &words),
        ) else {
            return;
        };
        let options = resolved.option_effects();
        let flags = options.regex_flags(version);
        if options.complete {
            let use_site = self.regex_use_for_command(call, &resolved, spec, proven, &options);
            let tracks_definition = spec.return_type_hook == Some(ReturnTypeHookId::Regexp)
                || spec.format_string_type == Some(FormatType::Regsub);
            for operand in resolved
                .pattern_args()
                .into_iter()
                .filter(|arg| arg.kind == PatternType::Regex)
            {
                let index = usize::from(operand.index);
                if let Some(text) = resolved.words.arguments().literal_at(index)
                    && let Some(&token) = tokens.get(index)
                    && text.len() <= MAX_INSPECT_BYTES
                {
                    let written = !proven.contains(&index);
                    let origin = (!written && tracks_definition)
                        .then(|| literal_origin(index))
                        .flatten();
                    self.check_command_regex_operand(
                        text,
                        token,
                        written,
                        origin,
                        (version, flags),
                        use_site,
                    );
                }
            }
        }

        if let Some(case) = spec.case_list {
            self.check_regex_cases(&resolved, tokens, proven, version, flags, *case);
        }
    }

    fn regex_use_for_command<'a>(
        &self,
        call: CallWords<'_>,
        resolved: &ResolvedInvocation<'_, 'a>,
        spec: &CommandSpec,
        proven: &[usize],
        options: &OptionEffects,
    ) -> RegexUse<'a> {
        if spec.return_type_hook == Some(ReturnTypeHookId::Regexp) {
            if options.reserved_trailing_words() == Some(1) {
                RegexUse::CompileOnly
            } else {
                let index = options.option_end.saturating_add(1);
                RegexUse::Predicate {
                    host_subject: self.host_regexp_subject(call, index),
                }
            }
        } else if spec.format_string_type == Some(FormatType::Regsub) {
            RegexUse::replacement(resolved, call.arg_tokens, proven).unwrap_or(RegexUse::Command)
        } else {
            RegexUse::Command
        }
    }

    fn host_regexp_subject(&self, call: CallWords<'_>, index: usize) -> Option<HostValue> {
        let expanded = call.arg_expand_in.get(1..).unwrap_or_default();
        let token = call.arg_tokens.get(index)?;
        if call.arg_single.get(index) != Some(&true)
            || expanded.get(index) == Some(&true)
            || token.kind != TokenType::Cmd
        {
            return None;
        }
        self.hostname_substitution(call.args.get(index)?, token.span.start())
    }

    fn check_command_regex_operand(
        &mut self,
        text: &str,
        token: Token,
        written: bool,
        origin: Option<Span>,
        engine: (TclVersion, RegexFlags),
        use_site: RegexUse<'_>,
    ) {
        if written {
            let _ = self.check_regex_word(text, token, engine.0, engine.1, use_site, true);
            return;
        }
        let origin =
            origin.and_then(|span| self.exact_regex_origin(text, span).map(|map| (span, map)));
        let mark = self.result.diagnostics.len();
        let _ = self.check_regex_pattern(
            text,
            origin.as_ref().map(|(_, map)| map),
            token.span,
            engine.1,
            engine.0,
            use_site,
        );
        if let Some((span, _)) = origin {
            self.keep_suppressed_regex_use_span(mark, span, token.span);
        }
    }

    /// The diagnostic policy still owns suppression. Keep the old call span
    /// when a use-line directive explicitly covers a projected finding.
    fn keep_suppressed_regex_use_span(&mut self, mark: usize, origin: Span, call: Span) {
        let line = self.cached_source_map().position_at(call.start()).line;
        let Ok(line) = i32::try_from(line) else {
            return;
        };
        let Some(codes) = self.result.suppressed_lines.get(&line) else {
            return;
        };
        for diagnostic in &mut self.result.diagnostics[mark..] {
            if (codes.contains("*") || codes.contains(diagnostic.code.as_str()))
                && origin.start() <= diagnostic.span.start()
                && diagnostic.span.end() <= origin.end()
            {
                diagnostic.span = call;
            }
        }
    }

    fn check_regex_cases(
        &mut self,
        resolved: &ResolvedInvocation<'_, '_>,
        tokens: &[Token],
        proven: &[usize],
        version: TclVersion,
        mut flags: RegexFlags,
        case: CaseListSpec,
    ) {
        let Some((invocation, inline)) = resolved.case_invocation() else {
            return;
        };
        flags.nocase = invocation.nocase;
        let mut earlier = Vec::new();
        let ordered = invocation.subject_index.is_some()
            && invocation.mode == CaseMatchMode::Regexp
            && case.clause_flags.is_empty();
        if let Some(index) = invocation.clause_list_index {
            if invocation.mode == CaseMatchMode::Regexp
                && let Some(text) = resolved.words.arguments().literal_at(index)
                && let Some(&token) = tokens.get(index)
            {
                self.check_regex_clause_list(
                    text,
                    token,
                    version,
                    flags,
                    case,
                    !proven.contains(&index),
                );
            }
        } else {
            let count = inline.len();
            for (position, clause) in inline.into_iter().enumerate() {
                if (clause.mode == CaseMatchMode::Regexp
                    || invocation.mode == CaseMatchMode::Regexp)
                    && let Some(text) = resolved.words.arguments().literal_at(clause.pattern_index)
                    && !case.is_keyword_pattern(text, position, count)
                    && let Some(&token) = tokens.get(clause.pattern_index)
                {
                    let written = !proven.contains(&clause.pattern_index);
                    let facts = self.check_regex_word(
                        text,
                        token,
                        version,
                        flags,
                        RegexUse::Command,
                        written,
                    );
                    if ordered && let Some(facts) = facts {
                        let span = written
                            .then(|| self.regex_word_source(text, token))
                            .flatten()
                            .and_then(|source| source.span(0..text.len()))
                            .unwrap_or(token.span);
                        self.check_regex_shadowing(&facts, span, &mut earlier);
                    }
                }
            }
        }
    }

    fn literal_regex_arguments(
        &self,
        args: &[String],
        tokens: &[Token],
        single: &[bool],
        proven: &[usize],
    ) -> Vec<Option<String>> {
        let config = self.lexer_config();
        let map = self.cached_source_map();
        tokens
            .iter()
            .enumerate()
            .map(|(index, &token)| {
                if proven.contains(&index) {
                    return args.get(index).cloned();
                }
                if single.get(index) != Some(&true)
                    || !matches!(token.kind, TokenType::Str | TokenType::Esc)
                {
                    return None;
                }
                recorded_word_value(map.token_text(token), token.kind == TokenType::Str, &config)
                    .map(std::borrow::Cow::into_owned)
            })
            .collect()
    }

    fn check_regex_clause_list(
        &mut self,
        text: &str,
        token: Token,
        version: TclVersion,
        flags: RegexFlags,
        case: CaseListSpec,
        written: bool,
    ) {
        let config = self.lexer_config();
        let Ok(patterns) = regex_list_patterns(text, config, case) else {
            return;
        };
        let source = written
            .then(|| self.regex_word_source(text, token))
            .flatten();
        let mut earlier = Vec::new();
        for (pattern, range, decode) in patterns {
            let location = source
                .as_ref()
                .and_then(|source| source.slice(range.clone()))
                .and_then(|source| {
                    if decode {
                        source.project(&text[range], &pattern, false, config)
                    } else {
                        Some(source)
                    }
                });
            let facts = self.check_regex_pattern(
                &pattern,
                location.as_ref(),
                token.span,
                flags,
                version,
                RegexUse::Command,
            );
            if case.subject_args == 1
                && case.clause_flags.is_empty()
                && let Some(facts) = facts
            {
                let span = location
                    .as_ref()
                    .and_then(|source| source.span(0..pattern.len()))
                    .unwrap_or(token.span);
                self.check_regex_shadowing(&facts, span, &mut earlier);
            }
        }
    }

    fn check_regex_shadowing(
        &mut self,
        facts: &SyntaxFacts,
        span: Span,
        earlier: &mut Vec<LiteralBranch>,
    ) {
        const MAX_EARLIER_BRANCHES: usize = 64;
        let Some(branches) = facts.literal_branches() else {
            return;
        };
        if branches
            .iter()
            .all(|branch| earlier.iter().any(|prior| prior.covers(branch)))
        {
            self.result.diagnostics.push(Diagnostic::new(
                DiagCode::W320,
                span,
                "Every subject matched by this pattern is matched by an earlier switch pattern.",
                Severity::Warning,
            ));
        }
        earlier.extend(
            branches
                .into_iter()
                .take(MAX_EARLIER_BRANCHES - earlier.len()),
        );
    }

    fn check_regex_word(
        &mut self,
        text: &str,
        token: Token,
        version: TclVersion,
        flags: RegexFlags,
        use_site: RegexUse<'_>,
        written: bool,
    ) -> Option<SyntaxFacts> {
        if text.len() > MAX_INSPECT_BYTES {
            return None;
        }
        let source = written
            .then(|| self.regex_word_source(text, token))
            .flatten();
        self.check_regex_pattern(text, source.as_ref(), token.span, flags, version, use_site)
    }

    fn regex_word_source(&self, value: &str, token: Token) -> Option<PatternSource> {
        let source = self.cached_source_map();
        let raw = source.token_text(token);
        PatternSource::at(token.span.start() + u32::from(token.content_offset)).project(
            raw,
            value,
            token.kind == TokenType::Str,
            self.lexer_config(),
        )
    }

    fn exact_regex_origin(&self, value: &str, span: Span) -> Option<PatternSource> {
        // Some constant definitions have a writable span for only one
        // component of their value. Require an exact source slice before
        // using it as the identity projection for the entire pattern.
        let raw = self
            .source
            .get(span.start() as usize..span.end() as usize)?;
        (raw == value).then(|| PatternSource::at(span.start()))
    }

    /// The release whose regular expressions the document is read with.
    fn regex_version(&self) -> Option<TclVersion> {
        self.profile
            .runtime_base
            .or_else(|| (self.profile.name == "tcl").then_some(TclVersion::V9_1))
    }

    /// **E208** for a pattern that a command compiles later: `value`, which is
    /// written at `span`.
    pub(super) fn check_stored_regex(&mut self, value: &str, span: Span) {
        let Some(version) = self.regex_version() else {
            return;
        };
        if value.len() > MAX_INSPECT_BYTES {
            return;
        }
        let source = self.exact_regex_origin(value, span);
        self.check_regex_pattern(
            value,
            source.as_ref(),
            span,
            RegexFlags::default(),
            version,
            RegexUse::CompileOnly,
        );
    }

    pub(in crate::analyser) fn emit_irules_regex_expr_diagnostics(&mut self, token: Token) {
        if !self.profile.is_irules() || token.kind != TokenType::Str {
            return;
        }
        let config = self.lexer_config();
        let expression = {
            let source = self.cached_source_map();
            crate::expr_parser::parse_expr(source.token_text(token), Some(self.profile.name))
        };
        let offset = token.span.start() + u32::from(token.content_offset);
        let version = TclVersion::V8_4;
        let flags = RegexFlags::for_release(version);
        let mut pending = vec![&expression];
        let mut expression_tokens = None;
        while let Some(node) = pending.pop() {
            match node {
                ExprNode::Binary { op, left, right } => {
                    pending.push(right);
                    pending.push(left);
                    if *op == BinOp::MatchesRegex
                        && let ExprNode::String { text, start, end } = right.as_ref()
                        && let Some(body) = text.get(1..text.len().saturating_sub(1))
                        && let Some(value) =
                            recorded_word_value(body, text.starts_with('{'), &config)
                    {
                        let word = Span::new(offset + start, offset + end);
                        let location = PatternSource::at(word.start() + 1).project(
                            body,
                            &value,
                            text.starts_with('{'),
                            config,
                        );
                        let tokens = expression_tokens.get_or_insert_with(|| {
                            tcl_lexer::tokenise_expr_for_profile(
                                self.cached_source_map().token_text(token),
                                self.profile,
                            )
                        });
                        let use_site = RegexUse::IruleOperator {
                            host_subject: self.direct_hostname_subject(left, offset),
                            edit: matches_regex_edit_span(tokens, offset, *start, *end),
                        };
                        let _ = self.check_regex_pattern(
                            &value,
                            location.as_ref(),
                            word,
                            flags,
                            version,
                            use_site,
                        );
                    }
                }
                ExprNode::Unary { operand, .. } => pending.push(operand),
                ExprNode::Ternary {
                    condition,
                    true_branch,
                    false_branch,
                } => {
                    pending.extend([
                        condition.as_ref(),
                        true_branch.as_ref(),
                        false_branch.as_ref(),
                    ]);
                }
                ExprNode::Call { args, .. } => pending.extend(args),
                _ => {}
            }
        }
    }

    /// Recognise host and authority getters through transformations that
    /// preserve DNS separators.
    fn direct_hostname_subject(&self, node: &ExprNode, offset: u32) -> Option<HostValue> {
        let ExprNode::Command { text, start, .. } = node else {
            return None;
        };
        self.hostname_substitution(text, offset.checked_add(*start)?)
    }

    fn hostname_substitution(&self, text: &str, offset: u32) -> Option<HostValue> {
        match self.host_subject_origin(text, None, offset)? {
            HostSubject::Getter(value) => Some(value),
            HostSubject::Scalar(_) => None,
        }
    }

    fn host_subject_origin<'a>(
        &self,
        mut text: &'a str,
        mutations: Option<&crate::command_binding::ModuleCommandMutations>,
        offset: u32,
    ) -> Option<HostSubject<'a>> {
        use tcl_registry::byte_array_effect::ByteArrayEffect;

        if !self.profile.is_irules() {
            return None;
        }
        let registry = self.registry.as_deref()?;
        // Each layer has a single input word. Case folding and default
        // whitespace trimming preserve the ASCII authority separators.
        for _ in 0..8 {
            if let Some(name) = crate::value_provenance::pure_copy_source(text, self.lexer_config())
            {
                return Some(HostSubject::Scalar(name));
            }
            let (head, args) =
                crate::value_shapes::parse_command_substitution_with_spans_and_config(
                    text,
                    self.lexer_config(),
                )?;
            let name = crate::naming::normalise_qualified_name(&head);
            if mutations.is_some_and(|facts| {
                !facts.observed_binding_is_the_builtin(&name) || !facts.observed_proc_binding(&name)
            }) || super::super::utils::proc_shadows_call(&self.result.all_procs, &name, u32::MAX)
            {
                return None;
            }
            if let Some(mut value) = Self::builtin_host_getter(registry, &head, &name, &args) {
                if value == HostValue::Authority
                    && self.irule_event_at(offset) != Some("HTTP_REQUEST")
                {
                    value = HostValue::Host;
                }
                return Some(HostSubject::Getter(value));
            }
            if self.is_gtm_dns_name_getter(&head, &args, offset) {
                return Some(HostSubject::Getter(HostValue::Host));
            }
            let [(subcommand, _), (_, operand)] = args.as_slice() else {
                return None;
            };
            let subcommand = registry
                .get(&head)?
                .resolve_subcommand_for_dialect(subcommand, registry.own_surface_query())?;
            if !subcommand.pure
                || (subcommand.byte_array_effect != ByteArrayEffect::CaseFolds
                    && !subcommand.traits.contains(Traits::DEFAULT_WHITESPACE_TRIM))
            {
                return None;
            }
            text = text.get(operand.as_range())?;
        }
        None
    }

    fn is_gtm_dns_name_getter(&self, command: &str, args: &[(String, Span)], offset: u32) -> bool {
        use tcl_registry::f5::{DnsNameGetterValidity, IruleModule, dns_name_getter};

        if self.irule_module != Some(IruleModule::Gtm) {
            return false;
        }
        let dns_args: Vec<&str> = args.iter().map(|(arg, _)| arg.as_str()).collect();
        dns_name_getter(
            command,
            &dns_args,
            self.library_versions.bigip_version.as_deref(),
            self.irule_module,
            self.irule_event_at(offset),
        ) == DnsNameGetterValidity::Valid
    }

    fn builtin_host_getter(
        registry: &tcl_registry::CommandRegistry,
        head: &str,
        name: &str,
        args: &[(String, Span)],
    ) -> Option<HostValue> {
        use tcl_registry::irules_response::single_header_read_name;
        use tcl_registry::value_transfer::{EvalRoute, NativeEvalId};

        // HTTP::host accepts an optional setter value; only its zero-argument
        // getter is a host-like subject. The existing check recognizes this
        // source, but lexing it also admits whitespace and qualification.
        if name == "::HTTP::host" && args.is_empty() {
            return Some(HostValue::Authority);
        }
        let (field, _) = args.last()?;
        let literal = field
            .strip_prefix('{')
            .and_then(|word| word.strip_suffix('}'))
            .or_else(|| {
                field
                    .strip_prefix('"')
                    .and_then(|word| word.strip_suffix('"'))
            })
            .unwrap_or(field);
        // registry-axis-ok: irreducible — HTTP Host field-name comparison against an argument value; until never
        if literal.eq_ignore_ascii_case("host")
            && let Some(spec) = registry.get(head)
        {
            let header = match args {
                [_] => single_header_read_name(spec, &[Some(literal)]),
                [(operation, _), _] => {
                    single_header_read_name(spec, &[Some(operation), Some(literal)])
                }
                _ => None,
            };
            if header.is_some() {
                return Some(HostValue::Authority);
            }
        }
        // URI::host extracts a host from an arbitrary URI. The registry's
        // value-transfer route, not a second command-name list, owns it.
        if args.len() != 1 {
            return None;
        }
        let is_host =
            crate::value_transfer::resolved_literal_semantics(registry, head, &[&args[0].0])
                .and_then(|(semantics, _)| semantics.route())
                == Some(EvalRoute::Direct {
                    id: NativeEvalId::UriHost,
                });
        is_host.then_some(HostValue::Host)
    }

    fn check_regex_pattern(
        &mut self,
        value: &str,
        source: Option<&PatternSource>,
        fallback: Span,
        flags: RegexFlags,
        version: TclVersion,
        use_site: RegexUse<'_>,
    ) -> Option<SyntaxFacts> {
        let inspection = inspect_literal_pattern(value, version, flags)?;
        let model = version.string_character_model();
        let location = |span| source.and_then(|source| source.regex_span(value, model, span));
        let error = match inspection {
            Ok(facts) => {
                self.emit_parsed_regex_findings(value, &facts, use_site, fallback, location);
                return Some(facts);
            }
            Err(error) if error.code.is_pattern_error() => error,
            Err(_) => return None,
        };
        let severity = match use_site {
            RegexUse::Command
            | RegexUse::Replacement { .. }
            | RegexUse::CompileOnly
            | RegexUse::Predicate { .. } => Severity::Error,
            RegexUse::IruleOperator { .. } => Severity::Warning,
        };
        self.result.diagnostics.push(Diagnostic::new(
            DiagCode::E208,
            location(error.span).unwrap_or(fallback),
            format!("Invalid regular expression: {}", error.code.message()),
            severity,
        ));
        None
    }
    fn emit_parsed_regex_findings(
        &mut self,
        value: &str,
        facts: &SyntaxFacts,
        use_site: RegexUse<'_>,
        fallback: Span,
        location: impl Fn(tcl_regex::Span) -> Option<Span>,
    ) {
        if let RegexUse::Replacement {
            text,
            token,
            written,
        } = use_site
            && text.len() <= MAX_INSPECT_BYTES
        {
            self.check_regex_replacement(text, token, written, facts);
        }
        if !matches!(use_site, RegexUse::CompileOnly) {
            self.emit_regex_correctness(facts, fallback, &location);
        }
        let risk = if matches!(use_site, RegexUse::CompileOnly) {
            None
        } else {
            facts.repetition_risk()
        };
        if let Some(risk) = risk {
            let reason = match risk.kind {
                RepetitionRiskKind::NestedVariableRepeat => {
                    "An unbounded repetition contains a variable-length repetition of the same atom"
                }
                RepetitionRiskKind::OverlappingAlternatives => {
                    "A repeated alternation can consume the same text with different choices or numbers of iterations"
                }
                RepetitionRiskKind::AdjacentUnboundedRepeats => {
                    "Adjacent unbounded repetitions can divide the same input in multiple ways"
                }
            };
            self.result.diagnostics.push(Diagnostic::new(
                DiagCode::W303,
                location(risk.span).unwrap_or(fallback),
                format!("{reason}. Review matching cost on the target engine, especially for untrusted input."),
                Severity::Warning,
            ));
        }
        let host_subject = match use_site {
            RegexUse::IruleOperator { host_subject, .. } | RegexUse::Predicate { host_subject } => {
                host_subject
            }
            _ => None,
        };
        for (span, message) in
            network_pattern_findings(value, NetworkPatternScope::All { host_subject }, facts)
        {
            self.result.diagnostics.push(Diagnostic::new(
                DiagCode::W316,
                location(span).unwrap_or(fallback),
                message,
                Severity::Warning,
            ));
        }
        self.emit_irule_regex_advice(facts, use_site, fallback, risk, location);
    }

    fn emit_irule_regex_advice(
        &mut self,
        facts: &SyntaxFacts,
        use_site: RegexUse<'_>,
        fallback: Span,
        risk: Option<RepetitionRisk>,
        location: impl Fn(tcl_regex::Span) -> Option<Span>,
    ) {
        if matches!(
            use_site,
            RegexUse::Command | RegexUse::Replacement { .. } | RegexUse::CompileOnly
        ) {
            return;
        }
        let Some(event) = self
            .current_event
            .as_deref()
            .filter(|event| is_hot_event(event))
        else {
            return;
        };
        let (span, advice, fix) = if let Some((feature, message)) =
            facts.features.iter().find_map(|feature| {
                let message = match feature.kind {
                    SyntaxFeatureKind::Backreference => {
                        "This backreference can increase matching work."
                    }
                    SyntaxFeatureKind::Lookahead => "This lookahead can increase matching work.",
                    _ => return None,
                };
                Some((feature.span, message))
            }) {
            (
                location(feature).unwrap_or(fallback),
                message.to_owned(),
                None,
            )
        } else if let Some(risk) = risk {
            (
                location(risk.span).unwrap_or(fallback),
                "This ambiguous repetition can increase matching work.".to_owned(),
                None,
            )
        } else if let RegexUse::IruleOperator { edit, .. } = use_site
            && let Some((message, fix)) = literal_irule_comparison(facts, edit)
        {
            (fallback, message, fix)
        } else if is_literal_match(facts) {
            (
                fallback,
                "Consider a string comparison if the call only needs a boolean result.".to_owned(),
                None,
            )
        } else {
            return;
        };
        self.result.diagnostics.push(
            Diagnostic::new(
                DiagCode::Irule2101,
                span,
                format!(
                    "This regular expression runs in the high-frequency {event} event. {advice}"
                ),
                Severity::Hint,
            )
            .with_fixes(fix.into_iter().collect()),
        );
    }

    fn emit_regex_correctness(
        &mut self,
        facts: &SyntaxFacts,
        fallback: Span,
        location: impl Fn(tcl_regex::Span) -> Option<Span>,
    ) {
        for assertion in facts.contradictory_anchors() {
            let message = match assertion.kind {
                Anchor::Bol if facts.has_line_anchors() => {
                    "The preceding atom cannot match the newline this start-of-line anchor requires."
                }
                Anchor::Eol if facts.has_line_anchors() => {
                    "The following atom cannot match the newline this end-of-line anchor requires."
                }
                Anchor::Bol | Anchor::Bos => {
                    "This start anchor follows a term that must consume a character."
                }
                Anchor::Eol | Anchor::Eos => {
                    "This end anchor precedes a term that must consume a character."
                }
                _ => "This word boundary conflicts with an adjacent boundary.",
            };
            self.result.diagnostics.push(Diagnostic::new(
                DiagCode::W318,
                location(assertion.span).unwrap_or(fallback),
                message,
                Severity::Warning,
            ));
        }
        for &span in facts.empty_alternatives() {
            self.result.diagnostics.push(Diagnostic::new(
                DiagCode::W319,
                location(span).unwrap_or(fallback),
                "This alternation has an empty branch that can match without consuming input.",
                Severity::Hint,
            ));
        }
    }

    fn check_regex_replacement(
        &mut self,
        text: &str,
        token: Token,
        written: bool,
        facts: &SyntaxFacts,
    ) {
        let source = written
            .then(|| self.regex_word_source(text, token))
            .flatten();
        for reference in replacement_references(text.as_bytes()) {
            let group = reference.group;
            // The whole-match reference is always available.
            if group == 0 {
                continue;
            }
            let message = match facts.capture_participation(usize::from(group)) {
                None => format!(
                    "Replacement refers to capture group {group}, but the regular expression has {}.",
                    facts.capture_count
                ),
                Some(CaptureParticipation::Never) => format!(
                    "Capture group {group} can never participate, so this replacement reference expands to an empty string."
                ),
                Some(CaptureParticipation::Conditional | CaptureParticipation::Always) => continue,
            };
            let span = source
                .as_ref()
                .and_then(|source| source.span(reference.range))
                .unwrap_or(token.span);
            self.result.diagnostics.push(Diagnostic::new(
                DiagCode::W317,
                span,
                message,
                Severity::Warning,
            ));
        }
    }
}

fn is_literal_match(facts: &SyntaxFacts) -> bool {
    facts.linear_pattern().is_some_and(|elements| {
        elements
            .iter()
            .any(|element| matches!(element, LinearElement::Term(_)))
            && elements.iter().all(|element| match element {
                LinearElement::Anchor(Anchor::Bol | Anchor::Eol) => !facts.has_line_anchors(),
                LinearElement::Anchor(Anchor::Bos | Anchor::Eos) => true,
                LinearElement::Term(term) => {
                    term.repetition == Repetition::ONCE && term.single_character().is_some()
                }
                LinearElement::Anchor(_) => false,
            })
    })
}

fn matches_regex_edit_span(tokens: &[ExprToken], base: u32, start: u32, end: u32) -> Option<Span> {
    let index = tokens
        .binary_search_by_key(&start, |token| token.start)
        .ok()?;
    let pattern = &tokens[index];
    let operator = tokens[..index]
        .iter()
        .rev()
        .find(|token| token.kind != ExprTokenType::Whitespace)?;
    if pattern.kind != ExprTokenType::String
        || pattern.end != end
        || operator.kind != ExprTokenType::Operator
        || operator.text != BinOp::MatchesRegex.as_str()
    {
        return None;
    }
    Some(Span::new(
        base.checked_add(operator.start)?,
        base.checked_add(end)?.checked_add(1)?,
    ))
}

fn literal_irule_comparison(
    facts: &SyntaxFacts,
    edit: Option<Span>,
) -> Option<(String, Option<CodeFix>)> {
    let branch = facts.literal_predicate()?;
    let operator = match (branch.at_start, branch.at_end) {
        (true, true) => BinOp::StrEquals,
        (true, false) => BinOp::StartsWith,
        (false, true) => BinOp::EndsWith,
        (false, false) => BinOp::Contains,
    }
    .as_str();
    let advice = format!("Use '{operator}' for the equivalent literal comparison.");
    // The replacement sits inside an already braced Tcl expression. Only
    // emit it when a braced string preserves the literal bytes as written.
    let fix = edit
        .filter(|_| {
            !branch.text.contains(['{', '}', '\\'])
                && branch
                    .text
                    .bytes()
                    .all(|byte| byte == b' ' || byte.is_ascii_graphic())
        })
        .map(|span| {
            CodeFix::equivalent(
                span,
                format!("{operator} {{{}}}", branch.text),
                format!("Replace 'matches_regex' with '{operator}'"),
            )
        });
    Some((advice, fix))
}

#[derive(Clone, Copy)]
enum NetworkPatternScope {
    All { host_subject: Option<HostValue> },
    Alias(HostValue),
}

const IPV4_WILDCARD_SEPARATOR: &str =
    "This IPv4 separator is a wildcard. Use an escaped dot for a literal separator.";

/// Guess network intent from parsed terms for ASCII patterns.
fn network_pattern_findings(
    value: &str,
    scope: NetworkPatternScope,
    facts: &SyntaxFacts,
) -> Vec<(tcl_regex::Span, &'static str)> {
    if !value.is_ascii() {
        return Vec::new();
    }
    let host_subject = match scope {
        NetworkPatternScope::All { host_subject } => host_subject,
        NetworkPatternScope::Alias(subject) => Some(subject),
    };
    let Some(network) = network_pattern(facts, host_subject == Some(HostValue::Authority)) else {
        if matches!(scope, NetworkPatternScope::All { .. }) {
            return structured_ipv4_wildcards(facts)
                .into_iter()
                .flatten()
                .map(|span| (span, IPV4_WILDCARD_SEPARATOR))
                .collect();
        }
        return Vec::new();
    };
    let address_syntax = matches!(scope, NetworkPatternScope::All { .. }) || network.has_port;
    let host_terms = network.terms.as_slice();
    if host_subject == Some(HostValue::Authority)
        && network.whole_value
        && !network.has_port
        && let Some((last, hostname)) = host_terms.split_last()
        && last.kind == AtomKind::Wildcard
        && last.repetition
            == (Repetition {
                min: 0,
                max: Some(1),
            })
        && looks_like_dns_name(&hostname.split(is_literal_dot).collect::<Vec<_>>())
    {
        return vec![(
            last.span,
            "This optional dot is a wildcard. If you intend an optional trailing hostname dot, escape it.",
        )];
    }
    if let [term] = host_terms
        && address_syntax
        && term.repetition == Repetition::ONCE
        && is_ipv6_bracket_expression(*term)
    {
        return vec![(
            term.span,
            "This bracket expression matches one character. Escape the brackets to match a bracketed IPv6 address.",
        )];
    }
    if network.has_port
        && let Some((last, hostname)) = host_terms.split_last()
        && last.kind == AtomKind::Wildcard
        && last.repetition == Repetition::ONCE
        && looks_like_dns_name(&hostname.split(is_literal_dot).collect::<Vec<_>>())
    {
        return vec![(
            last.span,
            "This dot before the port is a wildcard. If you intend a literal trailing hostname dot, escape it.",
        )];
    }
    let labels: Vec<_> = host_terms.split(is_dot_separator).collect();
    let message = if network.anchored
        && labels.len() == 4
        && labels.iter().all(|label| looks_like_ipv4_component(label))
    {
        if !address_syntax {
            return Vec::new();
        }
        IPV4_WILDCARD_SEPARATOR
    } else {
        let dns_labels = if network.has_port && host_terms.last().is_some_and(is_literal_dot) {
            &labels[..labels.len() - 1]
        } else {
            &labels
        };
        if host_subject.is_none() || !looks_like_dns_name(dns_labels) {
            return Vec::new();
        }
        "This hostname separator is a wildcard. Use an escaped dot for a literal separator."
    };
    host_terms
        .iter()
        .filter(|term| term.kind == AtomKind::Wildcard && is_dot_separator(term))
        .map(|term| (term.span, message))
        .collect()
}

fn is_literal_dot(term: &LinearTerm<'_>) -> bool {
    term.repetition == Repetition::ONCE && term.single_character() == Some(u32::from(b'.'))
}

fn is_dot_separator(term: &LinearTerm<'_>) -> bool {
    is_literal_dot(term) || (term.repetition == Repetition::ONCE && term.kind == AtomKind::Wildcard)
}

fn structured_ipv4_wildcards(facts: &SyntaxFacts) -> Option<Vec<tcl_regex::Span>> {
    use LinearChoiceElement::{Choice, FixedRepeat, Linear};

    let elements = facts.linear_pattern_with_choices()?;
    let [
        Linear(LinearElement::Anchor(start)),
        body @ ..,
        Linear(LinearElement::Anchor(end)),
    ] = elements.as_slice()
    else {
        return None;
    };
    if !whole_value_anchors(Some(*start), Some(*end), facts.has_line_anchors()) {
        return None;
    }
    let has_repeat = body
        .iter()
        .any(|element| matches!(element, FixedRepeat { .. }));
    let mut has_group = has_repeat;
    let mut sequence = Vec::new();
    expand_ipv4_sequence(body, &mut sequence)?;
    let mut components = sequence.split(
        |element| matches!(element, Linear(LinearElement::Term(term)) if is_dot_separator(term)),
    );
    for _ in 0..4 {
        let valid = match components.next()? {
            [Choice(arms)] => {
                has_group = true;
                arms.iter()
                    .all(|arm| is_bounded_octet(arm.iter().copied().map(Some)))
            }
            [Linear(LinearElement::Term(term))]
                if has_repeat
                    && term.repetition.max.is_some()
                    && looks_like_ipv4_component(std::slice::from_ref(term)) =>
            {
                true
            }
            component => is_bounded_octet(component.iter().map(|element| match element {
                Linear(LinearElement::Term(term)) => Some(*term),
                _ => None,
            })),
        };
        if !valid {
            return None;
        }
    }
    if !has_group || components.next().is_some() {
        return None;
    }
    let mut spans = Vec::new();
    for element in sequence {
        if let Linear(LinearElement::Term(term)) = element
            && term.kind == AtomKind::Wildcard
            && is_dot_separator(term)
            && !spans.contains(&term.span)
        {
            spans.push(term.span);
        }
    }
    Some(spans)
}

fn expand_ipv4_sequence<'s, 'a>(
    elements: &'s [LinearChoiceElement<'a>],
    sequence: &mut Vec<&'s LinearChoiceElement<'a>>,
) -> Option<()> {
    // Four components have at most three independent digits each, plus three
    // separators. Choice arms remain compressed and are checked separately.
    const MAX_ELEMENTS: usize = 15;
    for element in elements {
        if let LinearChoiceElement::FixedRepeat {
            elements, count, ..
        } = element
        {
            let start = sequence.len();
            let count = usize::try_from(*count).ok()?;
            if count > MAX_ELEMENTS - start {
                return None;
            }
            expand_ipv4_sequence(elements, sequence)?;
            let end = sequence.len();
            if count * (end - start) > MAX_ELEMENTS - start {
                return None;
            }
            for _ in 1..count {
                sequence.extend_from_within(start..end);
            }
        } else {
            if sequence.len() == MAX_ELEMENTS {
                return None;
            }
            sequence.push(element);
        }
    }
    Some(())
}

fn is_bounded_octet<'a>(mut terms: impl Iterator<Item = Option<LinearTerm<'a>>>) -> bool {
    terms
        .try_fold((0u32, 0u32, 0u32), |(min, max, value), term| {
            let term = term?;
            let count = term.repetition.max?;
            let width = max.checked_add(count)?;
            if width > 3 {
                return None;
            }
            let digit = u32::from(term.max_ascii_digit()?);
            // For independent digit sets the maximum uses each greatest
            // digit at its maximum count. Inserting a digit cannot lower it.
            let value = (0..count).fold(value, |value, _| value * 10 + digit);
            Some((min + term.repetition.min, width, value))
        })
        .is_some_and(|(min, _, value)| min > 0 && u8::try_from(value).is_ok())
}

struct NetworkPattern<'a> {
    terms: Vec<LinearTerm<'a>>,
    anchored: bool,
    whole_value: bool,
    has_port: bool,
}

fn is_ipv6_bracket_expression(term: LinearTerm<'_>) -> bool {
    term.ordered_bracket_literals()
        .and_then(|members| {
            members
                .iter()
                .map(|member| char::from_u32(member.character).filter(char::is_ascii))
                .collect::<Option<String>>()
        })
        .is_some_and(|address| address.parse::<std::net::Ipv6Addr>().is_ok())
}

fn network_pattern(facts: &SyntaxFacts, authority: bool) -> Option<NetworkPattern<'_>> {
    let Some(elements) = facts.linear_pattern() else {
        return if authority {
            network_pattern_with_optional_port(facts)
        } else {
            None
        };
    };
    let (start, body) = match elements.as_slice() {
        [
            LinearElement::Anchor(anchor @ (Anchor::Bos | Anchor::Bol)),
            body @ ..,
        ] => (Some(*anchor), body),
        body => (None, body),
    };
    let (end, body) = match body {
        [
            body @ ..,
            LinearElement::Anchor(anchor @ (Anchor::Eos | Anchor::Eol)),
        ] => (Some(*anchor), body),
        body => (None, body),
    };
    let mut terms = consuming_terms(body)?;
    let whole_value = whole_value_anchors(start, end, facts.has_line_anchors());
    let has_port = if authority
        && whole_value
        && let Some(colon) = terms
            .iter()
            .rposition(|term| literal_byte(term) == Some(b':'))
        && colon > 0
        && is_port_suffix(&terms[colon..])
    {
        terms.truncate(colon);
        true
    } else {
        false
    };
    Some(NetworkPattern {
        terms,
        anchored: start.is_some() && end.is_some(),
        whole_value,
        has_port,
    })
}

fn network_pattern_with_optional_port(facts: &SyntaxFacts) -> Option<NetworkPattern<'_>> {
    let projection = facts.linear_optional_suffix()?;
    let [LinearElement::Anchor(start), host @ ..] = projection.prefix.as_slice() else {
        return None;
    };
    let [end] = projection.trailing_anchors.as_slice() else {
        return None;
    };
    if host.is_empty()
        || !whole_value_anchors(Some(*start), Some(*end), facts.has_line_anchors())
        || !is_port_suffix(&projection.suffix)
    {
        return None;
    }
    Some(NetworkPattern {
        terms: consuming_terms(host)?,
        anchored: true,
        whole_value: true,
        has_port: true,
    })
}

fn consuming_terms<'a>(elements: &[LinearElement<'a>]) -> Option<Vec<LinearTerm<'a>>> {
    elements
        .iter()
        .map(|element| match element {
            LinearElement::Term(term) => Some(*term),
            LinearElement::Anchor(_) => None,
        })
        .collect()
}

fn whole_value_anchors(start: Option<Anchor>, end: Option<Anchor>, line_anchors: bool) -> bool {
    (start == Some(Anchor::Bos) || (!line_anchors && start == Some(Anchor::Bol)))
        && (end == Some(Anchor::Eos) || (!line_anchors && end == Some(Anchor::Eol)))
}

/// A literal colon followed by a required sequence of at most five ASCII
/// digits. These bounds identify a port-shaped suffix for syntax advice.
fn is_port_suffix(terms: &[LinearTerm<'_>]) -> bool {
    let [colon, digits @ ..] = terms else {
        return false;
    };
    if literal_byte(colon) != Some(b':') {
        return false;
    }
    let maximum = digits.iter().try_fold(0u32, |digits, term| {
        let literal_digit = term
            .single_character()
            .and_then(|character| u8::try_from(character).ok())
            .is_some_and(|character| character.is_ascii_digit());
        if term.repetition.min == 0 || !(literal_digit || term.is_ascii_digits()) {
            return None;
        }
        digits.checked_add(term.repetition.max?)
    });
    maximum.is_some_and(|maximum| (1..=5).contains(&maximum))
}

fn literal_byte(term: &LinearTerm<'_>) -> Option<u8> {
    let AtomKind::Literal(character) = term.kind else {
        return None;
    };
    if term.repetition != Repetition::ONCE {
        return None;
    }
    u8::try_from(character).ok()
}

fn looks_like_ipv4_component(terms: &[LinearTerm<'_>]) -> bool {
    if let [term] = terms
        && term.is_ascii_digits()
        && matches!(
            (term.repetition.min, term.repetition.max),
            (1, Some(3) | None) | (3, Some(3))
        )
    {
        return true;
    }
    let Some(bytes) = terms.iter().map(literal_byte).collect::<Option<Vec<_>>>() else {
        return false;
    };
    !bytes.is_empty()
        && bytes.len() <= 3
        && bytes.iter().all(u8::is_ascii_digit)
        && std::str::from_utf8(&bytes).is_ok_and(|text| text.parse::<u8>().is_ok())
}

fn looks_like_dns_label(terms: &[LinearTerm<'_>]) -> bool {
    !terms.is_empty()
        && terms.len() <= 63
        && terms.first().and_then(literal_byte) != Some(b'-')
        && terms.last().and_then(literal_byte) != Some(b'-')
        && terms.iter().all(|term| {
            literal_byte(term).is_some_and(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
}

fn looks_like_dns_name(labels: &[&[LinearTerm<'_>]]) -> bool {
    labels.len() >= 2
        && labels.iter().all(|label| looks_like_dns_label(label))
        && labels.last().is_some_and(|label| {
            label
                .iter()
                .filter_map(literal_byte)
                .any(|byte| byte.is_ascii_alphabetic())
        })
}

type ByteRange = std::ops::Range<usize>;

type ListPattern<'a> = (std::borrow::Cow<'a, str>, ByteRange, bool);

fn regex_list_patterns(
    text: &str,
    config: LexerConfig,
    case: CaseListSpec,
) -> Result<Vec<ListPattern<'_>>, tcl_syntax::list::ListError> {
    let mut candidates = Vec::new();
    let mut scan = 0;
    while let Some(pattern) = tcl_syntax::list::find_element(text, scan)? {
        let Some(body) = tcl_syntax::list::find_element(text, pattern.next)? else {
            return Ok(Vec::new());
        };
        let raw = &text[pattern.value.clone()];
        let value = if pattern.literal {
            std::borrow::Cow::Borrowed(raw)
        } else {
            tcl_lexer::backslash_subst_in(raw, config.escapes)
        };
        candidates.push((value, pattern.value, !pattern.literal));
        scan = body.next;
    }
    let count = candidates.len();
    Ok(candidates
        .into_iter()
        .enumerate()
        .filter_map(|(position, candidate)| {
            (!case.is_keyword_pattern(&candidate.0, position, count)).then_some(candidate)
        })
        .collect())
}
