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

//! The literal-only checks over proven words: a check the walk abstains
//! from because a word it reads is not literal runs again, once the
//! compilation unit exists, over the value the lattice proves for that word
//! at its statement ([`crate::value_transfer::proven_word_value`]). A word
//! that is one whole command substitution is the value the lattice's own
//! route gives that call there ([`crate::value_transfer::SubstitutionReader`]),
//! read once where it sits and shared by every word that asks.
//!
//! The walk keeps every call with such a word ([`ProvenSite`]); the pass
//! substitutes each proven word — its text as a braced literal at the
//! word's own span — and runs each check the site's words could have
//! drawn. What a check reports is kept only at a word the lattice proved,
//! so nothing the walk reported is reported twice and nothing lands at a
//! span the user did not write; the index checks, which report at the
//! literal index a proven list or string makes checkable, keep what they
//! report over the proven words and did not report over the written ones.
//! A finding over a proven word carries no fix: its word is a substitution
//! the user wrote, which a fix would replace with a constant. A call nested
//! in a command substitution is read at the statement or terminator that
//! performs the substitution, as a call written on its own line is read at
//! its statement, and a `return`'s own words — its options — at the
//! terminator it lowers to. An index whose `$var` value the interval checks
//! bound is theirs: the re-run leaves a site they reported to them.

mod computed_classes;

use rustc_hash::FxHashMap;
use tcl_core_types::DiagCode;
use tcl_lexer::{Span, Token, TokenType};

use crate::analyser::state::Analyser;
use crate::compilation_unit::{CompilationUnit, FunctionUnit};
use crate::value_provenance::{ValueContributor, const_contributors_for_version, pure_copy_source};
use crate::value_transfer::{
    HostSubstitutions, StatementId, SubstitutionHost, SubstitutionReader, proven_return_word_value,
    proven_word_value, return_command_tokens,
};

/// The codes the pass may report, each at a proven word.
const PROVEN_CODES: [DiagCode; 9] = [
    DiagCode::W121,
    DiagCode::W127,
    DiagCode::W137,
    DiagCode::W138,
    DiagCode::W141,
    DiagCode::W145,
    DiagCode::W146,
    DiagCode::W200,
    DiagCode::W202,
];

/// A dispatch site's words as the walk reads them, borrowed.
#[derive(Clone, Copy)]
pub(in crate::analyser) struct CallWords<'a> {
    pub cmd_name: &'a str,
    pub cmd_tok: Token,
    pub args: &'a [String],
    pub arg_tokens: &'a [Token],
    pub arg_single: &'a [bool],
    /// Parallel to the whole argv, the command word at `0`.
    pub arg_expand_in: &'a [bool],
    pub scope_path: &'a [usize],
}

/// A call the walk dispatched with a word a literal-only check could not
/// read, owned until the pass reads the words' proven values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::analyser) struct ProvenSite {
    cmd_name: String,
    cmd_tok: Token,
    args: Vec<String>,
    arg_tokens: Vec<Token>,
    arg_single: Vec<bool>,
    arg_expand_in: Vec<bool>,
    scope_path: Vec<usize>,
}

impl ProvenSite {
    /// Keep the path below the procedure's root, whose ancestors are
    /// reconstructed when the fragment is grafted into the document.
    pub(in crate::analyser) fn relativise_scope(&mut self, body_scope: &[usize]) -> bool {
        if !self.scope_path.starts_with(body_scope) {
            return false;
        }
        self.scope_path.drain(..body_scope.len());
        true
    }

    /// Move an isolated body's recorded call into the whole-file analysis.
    pub(in crate::analyser) fn rebase(&mut self, offset: u32, body_scope: &[usize]) {
        for token in std::iter::once(&mut self.cmd_tok).chain(&mut self.arg_tokens) {
            token.span = Span::new(token.span.start() + offset, token.span.end() + offset);
        }
        let mut path = body_scope.to_vec();
        path.append(&mut self.scope_path);
        self.scope_path = path;
    }
}

/// A site's words with every proven word substituted.
struct ProvenWords<'a> {
    args: Vec<String>,
    arg_tokens: Vec<Token>,
    arg_single: Vec<bool>,
    /// The spans of the substituted words: the only places a finding over
    /// the proven words is kept.
    proven: Vec<Span>,
    /// The substituted argument indices.
    at: Vec<usize>,
    /// The absolute span of the statement or terminator whose words the
    /// site's are, where the interval checks anchor a finding.
    host: Option<Span>,
    /// Exact SSA use point for direct calls. Nested calls can still prove a
    /// value without associating it with a direct statement's provenance.
    statement: Option<(&'a FunctionUnit, StatementId)>,
}

/// Where a call word sits in a unit the solver reached.
#[derive(Clone, Copy, PartialEq, Eq)]
enum WordAddress {
    /// Word `word` of a call statement.
    Statement(StatementId, usize),
    /// Word `word` of call `call` of host `host`'s command substitutions.
    Substituted {
        host: usize,
        call: usize,
        word: usize,
    },
    /// Word `word` of the `return` command of `returns[at]`.
    Return { at: usize, word: usize },
}

/// Every call word of the unit's reached statements, of the command
/// substitutions their words and their blocks' terminators perform, and of
/// the `return` commands their blocks end with, by its absolute span.
struct WordIndex<'u> {
    words: FxHashMap<(u32, u32), (&'u FunctionUnit, WordAddress)>,
    /// The words of the commands that lower to a barrier, which the literal
    /// checks leave alone.
    barriers: FxHashMap<(u32, u32), (&'u FunctionUnit, StatementId)>,
    /// The calls that may run a script of their own in the same frame, such
    /// as `catch`, by their absolute span.
    around: Vec<(Span, &'u FunctionUnit, StatementId)>,
    /// Each host's command substitutions where they sit
    /// ([`HostSubstitutions`]), with the host's absolute span.
    hosts: Vec<(HostSubstitutions, Option<Span>)>,
    /// Each reached `return` terminator's block and words
    /// ([`return_command_tokens`]), with its absolute span.
    returns: Vec<(crate::cfg::BlockId, crate::ir::CommandTokens, Span)>,
    /// The document's dialect, under whose releases an escape may read apart.
    profile: Option<&'static tcl_dialect::DialectProfile>,
}

impl<'u> WordIndex<'u> {
    /// `wanted` is the sorted start of every word a site may prove: a host
    /// holding none has its substitutions left unlifted.
    fn build(
        units: impl Iterator<Item = &'u FunctionUnit>,
        wanted: &[u32],
        (source, config): (&str, tcl_lexer::LexerConfig),
        surface: &tcl_registry::model::DocumentCommandSurface<'_>,
    ) -> Self {
        let mut index = Self {
            words: FxHashMap::default(),
            barriers: FxHashMap::default(),
            around: Vec::new(),
            hosts: Vec::new(),
            returns: Vec::new(),
            profile: surface.commands().profile(),
        };
        let holds = |span: Option<Span>| {
            span.is_some_and(|span| {
                let at = wanted.partition_point(|&start| start < span.start());
                wanted.get(at).is_some_and(|&start| start < span.end())
            })
        };
        for fu in units {
            for &block in &fu.sccp.executable_blocks {
                let Some(cfg_block) = fu.cfg.blocks.get(&block) else {
                    continue;
                };
                for (at, statement) in cfg_block.statements.iter().enumerate() {
                    let span = Some(fu.abs_span(statement.span()));
                    if !holds(span) {
                        continue;
                    }
                    let id = StatementId { block, index: at };
                    if let crate::ir::Statement::Call {
                        tokens: Some(tokens),
                        ..
                    } = statement
                        && tokens.synthetic.is_none()
                    {
                        for (word, &span) in tokens.argv.iter().enumerate().skip(1) {
                            index.insert(fu, span, WordAddress::Statement(id, word));
                        }
                        index.around.extend(span.map(|span| (span, fu, id)));
                    }
                    if let crate::ir::Statement::Barrier {
                        tokens: Some(tokens),
                        ..
                    } = statement
                        && tokens.synthetic.is_none()
                    {
                        for &span in tokens.argv.iter().skip(1) {
                            let span = fu.abs_span(span);
                            (index.barriers).insert((span.start(), span.end()), (fu, id));
                        }
                    }
                    index.add_host(fu, SubstitutionHost::Statement(id), span, (config, surface));
                }
                let span = match &cfg_block.terminator {
                    Some(
                        crate::cfg::Terminator::Return { span, .. }
                        | crate::cfg::Terminator::Branch { span, .. },
                    ) => span.map(|span| fu.abs_span(span)),
                    _ => None,
                };
                if holds(span) {
                    index.add_host(
                        fu,
                        SubstitutionHost::Terminator(block),
                        span,
                        (config, surface),
                    );
                    index.add_return(fu, block, source, config);
                }
            }
        }
        index
    }

    /// Index the words of `block`'s `return` terminator, when it has one.
    fn add_return(
        &mut self,
        fu: &'u FunctionUnit,
        block: crate::cfg::BlockId,
        source: &str,
        config: tcl_lexer::LexerConfig,
    ) {
        let Some(tokens) = return_command_tokens(fu, block, source, config) else {
            return;
        };
        let at = self.returns.len();
        for (word, &span) in tokens.argv.iter().enumerate() {
            self.words
                .entry((span.start(), span.end()))
                .or_insert((fu, WordAddress::Return { at, word }));
        }
        let span = Span::new(
            tokens.argv.first().map_or(0, |span| span.start()),
            tokens.argv.last().map_or(0, |span| span.end()),
        );
        self.returns.push((block, tokens, span));
    }

    fn insert(&mut self, fu: &'u FunctionUnit, span: Span, address: WordAddress) {
        let span = fu.abs_span(span);
        self.words
            .entry((span.start(), span.end()))
            .or_insert((fu, address));
    }

    fn add_host(
        &mut self,
        fu: &'u FunctionUnit,
        host: SubstitutionHost,
        span: Option<Span>,
        (config, surface): (
            tcl_lexer::LexerConfig,
            &tcl_registry::model::DocumentCommandSurface<'_>,
        ),
    ) {
        let Some(host) = HostSubstitutions::in_unit(fu, host, config, Some(surface))
            .filter(|host| !host.calls.is_empty())
        else {
            return;
        };
        let at = self.hosts.len();
        for (call, lifted) in host.calls.iter().enumerate() {
            let Some(tokens) = &lifted.words else {
                continue;
            };
            for (word, &span) in tokens.argv.iter().enumerate().skip(1) {
                self.insert(
                    fu,
                    span,
                    WordAddress::Substituted {
                        host: at,
                        call,
                        word,
                    },
                );
            }
        }
        self.hosts.push((host, span));
    }

    /// The value the lattice proves at `address`, a whole-word command
    /// substitution's as `reader` reads it, and the absolute span of the
    /// statement or terminator whose words hold it.
    fn proven(
        &self,
        fu: &FunctionUnit,
        address: WordAddress,
        (config, reader): (tcl_lexer::LexerConfig, &SubstitutionReader<'_>),
    ) -> Option<(tcl_registry::value_transfer::ExactValue, Option<Span>)> {
        match address {
            WordAddress::Statement(id, word) => {
                let statement = fu
                    .cfg
                    .blocks
                    .get(&id.block)
                    .and_then(|block| block.statements.get(id.index))?;
                let host = Some(fu.abs_span(statement.span()));
                if let crate::ir::Statement::Call {
                    tokens: Some(tokens),
                    ..
                } = statement
                    && let Some(host) = HostSubstitutions::in_unit(
                        fu,
                        SubstitutionHost::Statement(id),
                        config,
                        None,
                    )
                    && host.may_be_written_before(
                        &fu.ssa,
                        tokens.argv_texts.get(word)?,
                        tokens.argv.get(word)?.start(),
                    )
                {
                    return None;
                }
                proven_word_value(fu, id, word, (config, self.profile), Some(reader))
                    .map(|(value, _)| (value, host))
            }
            WordAddress::Substituted { host, call, word } => {
                let (host, span) = self.hosts.get(host)?;
                let tokens = host.calls.get(call)?.words.as_ref()?;
                if host.may_be_written_before(
                    &fu.ssa,
                    tokens.argv_texts.get(word)?,
                    tokens.argv.get(word)?.start(),
                ) {
                    return None;
                }
                host.argument(fu, (call, word), (config, self.profile), Some(reader))
                    .map(|(value, _)| (value, *span))
            }
            WordAddress::Return { at, word } => {
                let (block, tokens, span) = self.returns.get(at)?;
                proven_return_word_value(fu, *block, tokens, word, (config, self.profile))
                    .map(|(value, _)| (value, Some(*span)))
            }
        }
    }
}

/// Whether the walk could not read `text` and the lattice may prove it: a
/// variable read, a word with substitutions and no command substitution,
/// or a word that is one whole command substitution, which the lattice's
/// own reader reads ([`SubstitutionReader`]).
fn may_be_proven(text: &str, token: &Token, single: bool, expanded: bool) -> bool {
    !expanded
        && ((single && token.kind == TokenType::Cmd)
            || (!text.contains('[')
                && text.contains('$')
                && (token.kind == TokenType::Var || !single)))
}

impl ProvenSite {
    /// Where each word the lattice may prove starts.
    fn candidates(&self) -> impl Iterator<Item = u32> + '_ {
        self.arg_tokens
            .iter()
            .enumerate()
            .filter(|&(at, token)| {
                self.args.get(at).is_some_and(|text| {
                    may_be_proven(
                        text,
                        token,
                        self.arg_single.get(at).copied().unwrap_or(false),
                        self.arg_expand_in.get(at + 1).copied().unwrap_or(false),
                    )
                })
            })
            .map(|(_, token)| token.span.start())
    }

    /// The site's words with each word the lattice proves at its statement
    /// substituted, or `None` when it proves none.
    fn proven<'a>(
        &self,
        index: &WordIndex<'a>,
        reading: (tcl_lexer::LexerConfig, &SubstitutionReader<'_>),
    ) -> Option<ProvenWords<'a>> {
        let mut words = ProvenWords {
            args: self.args.clone(),
            arg_tokens: self.arg_tokens.clone(),
            arg_single: self.arg_single.clone(),
            proven: Vec::new(),
            at: Vec::new(),
            host: None,
            statement: None,
        };
        let mut site = None;
        for (at, token) in self.arg_tokens.iter().enumerate() {
            let expanded = self.arg_expand_in.get(at + 1).copied().unwrap_or(false);
            let single = self.arg_single.get(at).copied().unwrap_or(false);
            let Some(text) = self.args.get(at) else {
                continue;
            };
            if !may_be_proven(text, token, single, expanded) {
                continue;
            }
            let Some(&(fu, address)) = index.words.get(&(token.span.start(), token.span.end()))
            else {
                continue;
            };
            // The words must be this call's own: the argument at `at` is
            // word `at + 1` of one statement or one command substitution.
            let (word, call) = match address {
                WordAddress::Statement(id, word) => (word, WordAddress::Statement(id, 0)),
                WordAddress::Substituted { host, call, word } => (
                    word,
                    WordAddress::Substituted {
                        host,
                        call,
                        word: 0,
                    },
                ),
                WordAddress::Return { at, word } => (word, WordAddress::Return { at, word: 0 }),
            };
            if word != at + 1 || site.is_some_and(|seen| seen != call) {
                continue;
            }
            let Some((value, host)) = index.proven(fu, address, reading) else {
                continue;
            };
            let Ok(text) = String::from_utf8(value.bytes) else {
                continue;
            };
            site = Some(call);
            words.host = host;
            if let WordAddress::Statement(id, _) = address {
                words.statement = Some((fu, id));
            }
            words.args[at] = text;
            words.arg_tokens[at] = Token::new(TokenType::Str, token.span);
            if let Some(single) = words.arg_single.get_mut(at) {
                *single = true;
            }
            words.proven.push(token.span);
            words.at.push(at);
        }
        (!words.at.is_empty()).then_some(words)
    }

    /// The whole written span of each proven command substitution.
    fn substituted_word_spans(&self, words: &ProvenWords<'_>, source: &str) -> Vec<Span> {
        words
            .at
            .iter()
            .filter_map(|&at| self.arg_tokens.get(at))
            .filter(|token| token.kind == TokenType::Cmd)
            .map(|token| tcl_lexer::word_span_at(source, token.span))
            .collect()
    }

    /// A single source span must account for every reaching definition.
    /// Check the witness against the independently proven runtime value.
    fn proven_literal_origin(
        &self,
        words: &ProvenWords<'_>,
        index: usize,
        config: tcl_lexer::LexerConfig,
    ) -> Option<Span> {
        let (fu, id) = words.statement?;
        let name = pure_copy_source(self.args.get(index)?, config)?;
        let symbol = fu.ssa.var_symbol(name)?;
        let version = *fu
            .ssa
            .blocks
            .get(&id.block)?
            .statements
            .get(id.index)?
            .uses
            .get(&symbol)?;
        let contributors = const_contributors_for_version(fu, name, version, config)?;
        match contributors.as_slice() {
            [
                ValueContributor {
                    value,
                    literal_span,
                },
            ] if value == words.args.get(index)? => *literal_span,
            _ => None,
        }
    }
}

impl Analyser {
    /// Keep `call` for [`Self::emit_proven_word_diagnostics`] when a word
    /// a literal-only check reads may have a proven value.
    pub(in crate::analyser) fn record_proven_site(&mut self, call: &CallWords<'_>) {
        let candidate = |at: usize| {
            let (Some(text), Some(token)) = (call.args.get(at), call.arg_tokens.get(at)) else {
                return false;
            };
            may_be_proven(
                text,
                token,
                call.arg_single.get(at).copied().unwrap_or(false),
                call.arg_expand_in.get(at + 1).copied().unwrap_or(false),
            )
        };
        if !(0..call.args.len()).any(candidate) {
            return;
        }
        self.proven_sites.push(ProvenSite {
            cmd_name: call.cmd_name.to_owned(),
            cmd_tok: call.cmd_tok,
            args: call.args.to_vec(),
            arg_tokens: call.arg_tokens.to_vec(),
            arg_single: call.arg_single.to_vec(),
            arg_expand_in: call.arg_expand_in.to_vec(),
            scope_path: call.scope_path.to_vec(),
        });
    }

    /// Run the literal-only checks again over the words `cu`'s lattice
    /// proves at each call the walk kept.
    pub(super) fn emit_proven_word_diagnostics(&mut self, cu: &CompilationUnit) {
        let sites = std::mem::take(&mut self.proven_sites);
        if sites.is_empty() {
            return;
        }
        let config = self.file_lexer_config();
        let registry = self.registry.clone();
        let registry = registry
            .as_deref()
            .unwrap_or_else(|| tcl_registry::default_registry());
        let surface = self.command_surface(registry);
        let mut wanted: Vec<u32> = sites.iter().flat_map(ProvenSite::candidates).collect();
        wanted.sort_unstable();
        let units = std::iter::once(&cu.top_level)
            .chain(cu.procedures.values())
            .chain(cu.methods.values())
            .chain(cu.body_units.values());
        let index = WordIndex::build(units, &wanted, (&self.source, config), &surface);
        let reader = SubstitutionReader::new(surface, &cu.command_mutations, config);
        let reading = (config, &reader);
        let mut proven: Vec<Option<ProvenWords<'_>>> = sites
            .iter()
            .map(|site| site.proven(&index, reading))
            .collect();
        // A callback of unknown effect runs only while some command does.
        let mut unread: Vec<u32> = (sites.iter().zip(&proven))
            .filter(|(site, words)| {
                words.as_ref().map_or(0, |words| words.at.len()) < site.candidates().count()
            })
            .flat_map(|(site, _)| site.candidates())
            .collect();
        unread.sort_unstable();
        let between = cu.units_between_callbacks(registry, config, &unread);
        if !between.is_empty() {
            let index = WordIndex::build(between.iter(), &unread, (&self.source, config), &surface);
            for (site, words) in sites.iter().zip(&mut proven) {
                let known = words.as_ref().map_or(0, |words| words.at.len());
                if let Some(more) = site.proven(&index, reading)
                    && more.at.len() > known
                {
                    *words = Some(more);
                }
            }
        }
        let classes = self.computed_classes(&sites, &proven, &index, config);
        self.settle_w123_computed_classes(&classes, &index, config);
        let proven: Vec<(&ProvenSite, ProvenWords<'_>)> = (sites.iter().zip(proven))
            .filter_map(|(site, words)| words.map(|words| (site, words)))
            .collect();
        if proven.is_empty() {
            return;
        }
        let facts = super::validity::UserResolutionFacts::build(self);
        for (site, words) in &proven {
            self.rerun_literal_checks(site, words, &facts);
        }
    }

    /// The checks over one site's proven words.
    fn rerun_literal_checks(
        &mut self,
        site: &ProvenSite,
        words: &ProvenWords<'_>,
        facts: &super::validity::UserResolutionFacts,
    ) {
        let marks = (
            self.result.diagnostics.len(),
            self.dsl_gate_sites.len(),
            self.pending_arity.len(),
        );
        let cmd_name = site.cmd_name.as_str();
        self.emit_binary_field_version_gates(
            cmd_name,
            site.cmd_tok,
            &words.args,
            &words.arg_tokens,
            &words.arg_single,
        );
        self.record_dsl_format_sites(cmd_name, site.cmd_tok, &words.args, &words.arg_tokens);
        self.emit_w121_invalid_subnet_mask(cmd_name, &words.args, &words.arg_tokens);
        self.emit_w127_closed_values(
            cmd_name,
            &words.args,
            &words.arg_tokens,
            site.arg_expand_in.get(1..).unwrap_or(&[]),
            site.cmd_tok,
            &site.scope_path,
        );
        self.emit_w146_literal_argument_validation(
            cmd_name,
            &words.args,
            &words.arg_tokens,
            &words.arg_single,
            site.arg_expand_in.get(1..).unwrap_or(&[]),
            &site.scope_path,
        );
        if words.at.first() == Some(&0) {
            self.emit_w145_for_proven_word(
                cmd_name,
                &words.args[0],
                site.cmd_tok,
                &words.arg_tokens,
            );
        }
        // W145 at an option word, from the option walk W004 shares.
        self.emit_w004_dialect_invalid_option(
            cmd_name,
            &words.args,
            &words.arg_tokens,
            site.arg_expand_in.get(1..).unwrap_or(&[]),
            &site.scope_path,
        );
        // A check that anchors at the whole written word covers a command
        // substitution's closing `]`, which its token's span stops short of.
        let whole = site.substituted_word_spans(words, &self.source);
        let at_proven = |code: DiagCode, span: Span| {
            PROVEN_CODES.contains(&code) && (words.proven.contains(&span) || whole.contains(&span))
        };
        let found = self.result.diagnostics.split_off(marks.0);
        self.result.diagnostics.extend(
            found
                .into_iter()
                .filter(|diagnostic| at_proven(diagnostic.code, diagnostic.span))
                .map(|diagnostic| diagnostic.with_fixes(Vec::new())),
        );
        let gated = self.dsl_gate_sites.split_off(marks.1);
        self.dsl_gate_sites.extend(
            gated
                .into_iter()
                .filter(|gate| at_proven(gate.code, gate.span)),
        );
        let verdicts: Vec<_> = self
            .pending_arity
            .split_off(marks.2)
            .into_iter()
            .filter(|(_, _, _, diagnostic)| at_proven(diagnostic.code, diagnostic.span))
            .map(|(name, ns, enforce_order, diagnostic)| {
                (name, ns, enforce_order, diagnostic.with_fixes(Vec::new()))
            })
            .collect();
        self.settle_builtin_verdicts(facts, verdicts);
        let relations = self.proven_option_relations(&super::validity::ProvenCall {
            cmd_name,
            cmd_tok: site.cmd_tok,
            written: (&site.args, &site.arg_tokens),
            proven: (&words.args, &words.arg_tokens),
            arg_expand_in: &site.arg_expand_in,
            scope_path: &site.scope_path,
        });
        self.settle_builtin_verdicts(facts, relations);
        self.rerun_index_checks(site, words);
        let config = self.lexer_config();
        self.emit_regex_command_diagnostics(
            CallWords {
                cmd_name,
                cmd_tok: site.cmd_tok,
                args: &words.args,
                arg_tokens: &words.arg_tokens,
                arg_single: &words.arg_single,
                arg_expand_in: &site.arg_expand_in,
                scope_path: &site.scope_path,
            },
            &words.at,
            |index| site.proven_literal_origin(words, index, config),
        );
    }

    /// W230 and W232 over the proven words: an index the written list or
    /// string could not be checked against is checked against the proven
    /// one, and what the written words or the interval checks already drew
    /// is not drawn again.
    fn rerun_index_checks(&mut self, site: &ProvenSite, words: &ProvenWords<'_>) {
        let numbers = self.grammar().numbers;
        let config = self.lexer_config();
        let context = self.analysis_context();
        let run = |args: &[String], tokens: &[Token]| {
            let mut found = super::super::bounds_checks::list_index_diagnostics(
                &site.cmd_name,
                args,
                tokens,
                numbers,
                &config,
                &context,
            );
            if !found.is_empty()
                && self.list_bounds_shadowed(
                    &site.cmd_name,
                    site.cmd_tok.span.start(),
                    Some(&site.scope_path),
                )
            {
                found.clear();
            }
            found.extend(super::super::bounds_checks::string_index_diagnostics(
                &site.cmd_name,
                args,
                tokens,
                crate::interval_bounds::BoundsRelease {
                    numbers,
                    ..self.bounds_release()
                },
            ));
            found
        };
        let written = run(&site.args, &site.arg_tokens);
        for diagnostic in run(&words.args, &words.arg_tokens) {
            let drawn = written.iter().any(|seen| {
                seen.code == diagnostic.code
                    && seen.span == diagnostic.span
                    && seen.message == diagnostic.message
            });
            if !drawn && !self.interval_reported(site, words.host, &diagnostic) {
                self.result.diagnostics.push(diagnostic);
            }
        }
    }

    /// Whether the interval checks reported the access `diagnostic` is
    /// anchored at: its index is a written `$var`, and they reported that
    /// variable's index under the same code at the site's host.
    fn interval_reported(
        &self,
        site: &ProvenSite,
        host: Option<Span>,
        diagnostic: &crate::analyser::types::Diagnostic,
    ) -> bool {
        let Some(host) = host else {
            return false;
        };
        site.arg_tokens
            .iter()
            .zip(&site.args)
            .find(|(token, _)| token.span == diagnostic.span)
            .and_then(|(_, text)| crate::interval_bounds::plain_var_name(text, self.lexer_config()))
            .is_some_and(|name| {
                self.interval_index_sites
                    .contains(&(diagnostic.code, host, name))
            })
    }
}
