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

//! Variable-reference scanning utilities for compiler passes.
//!
//! [`VarReferenceScanner`] scans Tcl words and scripts for referenced
//! variable names.  It tokenises the input with the Rust lexer, collects
//! `VAR` tokens, and optionally recurses into command substitutions.
//!
//! Results are cached in a bounded LRU keyed by source text *and* scan
//! mode — the same word/script strings are scanned repeatedly across SSA,
//! GVN, and interprocedural passes, and the two modes
//! ([`VarReferenceScanner::scan_word`] vs
//! [`VarReferenceScanner::scan_script`]) can legitimately disagree about
//! the same text.

use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, VecDeque};

use tcl_lexer::{Lexer, LexerConfig, SourceMap, Span, Token, TokenType};
use tcl_registry::{ArgRole, CommandRegistry};

use crate::expr_ast::ExprNode;
use crate::ir::Statement;
use crate::segmenter::SegmentedCommand;
use crate::tcl_expr_eval::{
    ConditionReading, ExpressionSuccess, FoldPolicy, PlaceBindings, constant_condition,
    literal_arithmetic_raises, short_circuit_rhs, trusted_existence_query,
};

/// One argument word whose registry role **is** a variable name
/// ([`ArgRole::names_variable`]) — the cell it denotes, where it is written,
/// and how it is spelled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameRoleWord {
    /// The word's text as written, delimiters already stripped by the
    /// segmenter — `m`, `arr(k)`, or, for a brace-quoted word, its content
    /// verbatim (`[set {$n}]` gives `$n`).  Raw so a consumer that needs the
    /// array element (`crate::naming::split_array_name_braced`) still has it;
    /// [`Self::base_name`] is the canonical cell name.
    pub word: String,
    /// The word's own source span, i.e. what a reference / highlight /
    /// rename provider points at.
    pub span: Span,
    /// The word is a single brace-quoted token, so Tcl substitutes nothing
    /// inside it and its content is the name verbatim.
    pub braced_literal: bool,
    /// Which naming role the registry gave the word.
    pub role: ArgRole,
    /// Index into the command's own `texts` / `argv` (0 is the command name,
    /// so this is always ≥ 1).
    pub word_index: usize,
}

impl NameRoleWord {
    /// The canonical cell name — [`Self::word`] with any array-element
    /// suffix dropped, honouring `braced_literal`.
    #[must_use]
    pub fn base_name(&self) -> &str {
        crate::naming::normalise_var_name_braced(&self.word, self.braced_literal)
    }
}

/// Every argument of `cmd` whose registry role names a variable, in argument
/// order.
///
/// **The** answer to "which words of this command are variable names?", so
/// the analyser's reference recorder, the dead-store suppressor's
/// substitution scan, and the LSP's cursor resolver cannot disagree about a
/// command they were never taught by name. Roles come from
/// [`CommandRegistry::arg_indices_for_role`], so any spec that declares a
/// `VarRead` / `VarWrite` position contributes — `set` (one-argument read
/// form), `info exists`, `array get`, `unset`, `incr`, a dialect command, or
/// one added tomorrow.
///
/// A **computed** name (`set $n`, `incr [pick]`) is skipped: its cell is not
/// statically known, and the `$n` inside it is already an ordinary read the
/// token scan sees. A brace-quoted word is *not* computed — braces suppress
/// substitution, so `{$n}` is the literal name `$n`.
#[must_use]
pub fn variable_name_role_words(
    cmd: &SegmentedCommand,
    registry: &CommandRegistry,
) -> Vec<NameRoleWord> {
    role_words(cmd, registry, crate::naming::is_dynamic_word)
}

/// [`variable_name_role_words`] with the words whose array is written and only
/// the element computed: `info exists a($k)`.
#[must_use]
pub fn variable_or_array_name_role_words(
    cmd: &SegmentedCommand,
    registry: &CommandRegistry,
) -> Vec<NameRoleWord> {
    role_words(cmd, registry, |word| {
        let array = word.split_once('(').filter(|_| word.ends_with(')'));
        crate::naming::is_dynamic_word(array.map_or(word, |(array, _)| array))
    })
}

fn role_words(
    cmd: &SegmentedCommand,
    registry: &CommandRegistry,
    is_computed: impl Fn(&str) -> bool,
) -> Vec<NameRoleWord> {
    if cmd.texts.is_empty() {
        return Vec::new();
    }
    let head = cmd.name();
    let args: Vec<&str> = cmd.args().iter().map(String::as_str).collect();
    let mut out: Vec<NameRoleWord> = Vec::new();
    for &role in ArgRole::ALL {
        if !role.names_variable() {
            continue;
        }
        for idx in registry.arg_indices_for_role(head, &args, role) {
            let word = idx + 1;
            let (Some(tok), Some(text)) = (cmd.argv.get(word), cmd.texts.get(word)) else {
                continue;
            };
            let braced_literal =
                tok.kind == TokenType::Str && cmd.single_token_word.get(word) == Some(&true);
            if !braced_literal && is_computed(text) {
                continue;
            }
            if crate::naming::normalise_var_name_braced(text, braced_literal).is_empty() {
                continue;
            }
            out.push(NameRoleWord {
                word: text.clone(),
                span: tok.span,
                braced_literal,
                role,
                word_index: word,
            });
        }
    }
    out.sort_by_key(|w| w.span.start());
    out.dedup_by(|a, b| a.span == b.span);
    out
}

/// Options controlling what a [`VarReferenceScanner`] looks for.
#[allow(clippy::struct_excessive_bools)] // option flags, not a state machine
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VarScanOptions {
    /// When `true`, also collect variable names passed as
    /// `ArgRole::VarRead` arguments to known commands.
    pub include_var_read_roles: bool,
    /// When `true`, recurse into `[…]` command substitutions.
    pub recurse_cmd_substitutions: bool,
    /// When `true`, a read-modify-write command (`incr` / `append` /
    /// `lappend` — the `READS_BEFORE_WRITE` trait) also reports its
    /// `VarWrite` target as a *read* (it reads the prior value).  Name-level
    /// only — intended for dead-store / unused-variable liveness recovery,
    /// kept out of SSA `uses` so read-before-set versioning is unperturbed.
    pub include_reads_before_write: bool,
    /// When `true`, report constant-keyed array elements as their own
    /// variables (`arr(k)`) instead of the conflated base — the SSA build's
    /// per-element naming ([`crate::naming::element_var_name`]). Off for
    /// name-level consumers (unused-variable liveness, scope bookkeeping),
    /// which reason about the base.
    pub element_qualified: bool,
}

impl Default for VarScanOptions {
    fn default() -> Self {
        Self {
            include_var_read_roles: false,
            recurse_cmd_substitutions: true,
            include_reads_before_write: false,
            element_qualified: false,
        }
    }
}

/// Default maximum LRU cache size.
const DEFAULT_CACHE_SIZE: usize = 512;

/// Scan Tcl words/scripts for referenced variable names.
///
/// Results are cached in a bounded LRU keyed by source text, scan mode, and
/// this scanner's normalised exact lexer config. The same word/script strings are scanned repeatedly across SSA,
/// GVN, and interprocedural passes, so caching avoids redundant
/// lexer creation and tokenisation. The mode is part of the key because
/// value-body and script-body scans of identical text give different
/// answers (`set literal {$x}` reads `x` as a value word, nothing as a
/// script).
pub struct VarReferenceScanner {
    options: VarScanOptions,
    /// Exact lexical policy for the local words / bodies this scanner reads.
    /// Source-coordinate offsets and the whole-file BOM rule are normalised at
    /// construction because every scan owns a fresh offset-zero buffer.
    config: LexerConfig,
    /// Bounded LRU: `order` tracks access recency, `cache` stores results.
    cache: HashMap<CacheKey, BTreeSet<String>>,
    order: VecDeque<CacheKey>,
    cache_size: usize,
}

/// LRU key: the scanned text, the mode it was scanned in (`quoted_body` — see
/// [`scan_tokens`]), and the exact local lexical policy.
type CacheKey = (String, bool, LexerConfig);

impl VarReferenceScanner {
    /// Create a new scanner with the given options and default cache size.
    #[must_use]
    pub fn new(options: VarScanOptions) -> Self {
        // dialect-drift-ok: standalone ingress; document callers use with_config or for_registry.
        Self::with_config(options, LexerConfig::default())
    }

    /// Create a scanner under an exact lexer configuration.
    ///
    /// Scanner inputs are extracted words or nested scripts, never the whole
    /// file. Normalising here keeps every token span local to its [`SourceMap`]
    /// while preserving all dialect grammar axes.
    #[must_use]
    pub fn with_config(options: VarScanOptions, config: LexerConfig) -> Self {
        Self::with_config_and_cache_size(options, config, DEFAULT_CACHE_SIZE)
    }

    /// Create a scanner for a registry-backed compatibility caller that does
    /// not already carry the document's exact [`LexerConfig`].
    #[must_use]
    pub fn for_registry(options: VarScanOptions, registry: &CommandRegistry) -> Self {
        Self::with_config(options, LexerConfig::for_profile(registry.profile()))
    }

    /// Create a new scanner with a custom cache size.
    #[must_use]
    pub fn with_cache_size(options: VarScanOptions, cache_size: usize) -> Self {
        // dialect-drift-ok: standalone ingress, as new; document callers carry a config.
        Self::with_config_and_cache_size(options, LexerConfig::default(), cache_size)
    }

    /// [`Self::with_config`] with a custom cache size.
    #[must_use]
    pub fn with_config_and_cache_size(
        options: VarScanOptions,
        config: LexerConfig,
        cache_size: usize,
    ) -> Self {
        Self {
            options,
            config: config.nested().normalized(),
            cache: HashMap::new(),
            order: VecDeque::new(),
            cache_size,
        }
    }

    /// Whether this scanner reports element-qualified names
    /// ([`VarScanOptions::element_qualified`]).
    #[must_use]
    pub fn element_qualified(&self) -> bool {
        self.options.element_qualified
    }

    /// The normalised local-source lexer configuration owned by this scanner.
    #[must_use]
    pub fn lexer_config(&self) -> LexerConfig {
        self.config
    }

    /// The canonical name this scanner's consumer records for a raw
    /// variable word: element-qualified or base, per the options.
    #[must_use]
    pub fn canonical_name<'a>(&self, raw: &'a str) -> &'a str {
        self.canonical_name_braced(raw, false)
    }

    /// [`Self::canonical_name`] for a word whose delimiters make its content a
    /// literal name — a brace-quoted write target (`set {$n} 1`) or the
    /// `${…}` reference form. See
    /// [`crate::naming::element_var_name_braced`]: the content is the name
    /// verbatim, `$` and all.
    #[must_use]
    pub fn canonical_name_braced<'a>(&self, raw: &'a str, braced_literal: bool) -> &'a str {
        if self.options.element_qualified {
            crate::naming::element_var_name_braced(raw, braced_literal)
        } else {
            crate::naming::normalise_var_name_braced(raw, braced_literal)
        }
    }

    /// Scan one Tcl word for variable references (LRU-cached).
    ///
    /// `text` is already-extracted word/value text whose own enclosing
    /// quotes or braces were stripped by whatever produced it, so it is
    /// scanned in *value body* mode — see [`scan_tokens`].
    pub fn scan_word(&mut self, text: &str, registry: &CommandRegistry) -> BTreeSet<String> {
        self.scan_cached(text, registry, true)
    }

    /// Scan a Tcl script for variable references (LRU-cached).
    ///
    /// `source` is a genuine script body (an `eval`/`catch`/`uplevel` body,
    /// a proc body), so ordinary top-level Tcl word-splitting and
    /// brace-quoting apply: a `{…}` word inside it really does suppress
    /// substitution. Use [`Self::scan_word`] for a value word.
    pub fn scan_script(&mut self, source: &str, registry: &CommandRegistry) -> BTreeSet<String> {
        self.scan_cached(source, registry, false)
    }

    /// The variables that the commands in `text` read by name, if something
    /// runs it: `x` in `set x`. Empty unless the options ask for such reads.
    pub(crate) fn names_read_if_run(
        &self,
        text: &str,
        registry: &CommandRegistry,
    ) -> BTreeSet<String> {
        if !self.options.include_var_read_roles {
            return BTreeSet::new();
        }
        scan_var_read_role_names(
            text,
            registry,
            self.options.include_reads_before_write,
            self.options.element_qualified,
            self.config,
        )
    }

    /// The variables that `stmt` reads by a name only a literal argument
    /// expansion spells: `n` in `incr {*}{n 3}`.
    pub(crate) fn names_read_by_expansion(
        &self,
        stmt: &Statement,
        registry: &CommandRegistry,
    ) -> BTreeSet<String> {
        use crate::registry_invocation::{EffectiveInvocationWord, expanded_command_arguments};
        let (Statement::Call { tokens, .. } | Statement::Barrier { tokens, .. }) = stmt else {
            return BTreeSet::new();
        };
        let words =
            (tokens.as_ref()).and_then(|tokens| expanded_command_arguments(tokens, &self.config));
        let Some(words) = words else {
            return BTreeSet::new();
        };
        let words = words.into_iter().map(|word| match word {
            EffectiveInvocationWord::Literal(text) => text,
            _ => String::new(),
        });
        let command = std::iter::once(stmt.canonical_command_or_source().to_owned()).chain(words);
        let command = tcl_syntax::list::join_list(command);
        scan_var_read_role_names(
            &command,
            registry,
            true,
            self.options.element_qualified,
            self.config,
        )
    }

    /// Reads of a parsed expression in Tcl evaluation order.
    pub(crate) fn scan_expression(
        &mut self,
        expr: &ExprNode,
        registry: &CommandRegistry,
    ) -> BTreeSet<String> {
        self.scan_expression_at(expr, registry, 0)
    }

    fn scan_expression_at(
        &mut self,
        expr: &ExprNode,
        registry: &CommandRegistry,
        depth: u32,
    ) -> BTreeSet<String> {
        let mut names = BTreeSet::new();
        visit_expression_operands(
            expr,
            FoldPolicy::from_registry(registry),
            &mut |operand, _| {
                names.extend(self.scan_operand(operand, registry, depth));
            },
        );
        names
    }

    /// Whether every reachable read of this place is protected by an
    /// existence test. Keep those reads in SSA for liveness.
    pub(crate) fn expression_guards_read(
        &mut self,
        expr: &ExprNode,
        name: &str,
        reading: ConditionReading<'_>,
    ) -> bool {
        let walk = ExpressionWalk {
            policy: reading.policy,
            place: Some(PlaceBindings::new(name, reading)),
            stop_at_error: false,
        };
        let mut guarded = false;
        let mut unguarded = false;
        walk.visit(expr, false, false, 0, &mut |step| {
            let ExpressionStep::Operand {
                node: operand,
                bound,
                ..
            } = step
            else {
                return false;
            };
            let reads = self.scan_operand(operand, reading.registry, 0);
            if reads.contains(name) {
                let safe = bound || query_observes_name(operand, name, reading);
                guarded |= safe;
                unguarded |= !safe;
            } else if crate::naming::element_key(name)
                .is_some_and(|element| reads.contains(element.array()))
                && query_observes_name(operand, name, reading)
            {
                // A query under a computed key reads the whole array, which
                // the SSA fans over every element it knows, so a literal
                // element is read here only through the query that observes
                // it (`[info exists a($k)]` for `a(j)`). Any other
                // whole-array operand is no read of the element here, as
                // before (S14).
                guarded = true;
            }
            false
        });
        guarded && !unguarded
    }

    fn scan_operand(
        &mut self,
        node: &ExprNode,
        registry: &CommandRegistry,
        depth: u32,
    ) -> BTreeSet<String> {
        match node {
            ExprNode::Var { text, .. }
            | ExprNode::Raw { text }
            | ExprNode::CompiledWord {
                text,
                braced: false,
            } => self.scan_expression_word(text, registry, depth),
            ExprNode::Command { text, .. } => {
                if let Some(word) = node.substituted_word_source() {
                    self.scan_expression_word(&word, registry, depth)
                } else {
                    self.scan_expression_word(text, registry, depth)
                }
            }
            ExprNode::String { text, .. } => tcl_syntax::expr::quoted_string_body(text)
                .map_or_else(BTreeSet::new, |body| {
                    self.scan_expression_word(body, registry, depth)
                }),
            // At the depth limit retain the conservative syntactic read set.
            node if self.element_qualified() => node
                .vars_element_qualified_with_config(self.config)
                .into_iter()
                .collect(),
            node => node.vars_with_config(self.config).into_iter().collect(),
        }
    }

    fn scan_expression_word(
        &mut self,
        text: &str,
        registry: &CommandRegistry,
        depth: u32,
    ) -> BTreeSet<String> {
        let mut names = self.scan_word(text, registry);
        names.extend(self.scan_nested_expressions(text, registry, depth));
        names
    }

    /// The names the braced expressions of a word's nested commands read:
    /// `x` in `[f [expr {$x}]]`.
    pub(crate) fn scan_nested_expressions(
        &mut self,
        text: &str,
        registry: &CommandRegistry,
        depth: u32,
    ) -> BTreeSet<String> {
        let mut names = BTreeSet::new();
        if self.options.recurse_cmd_substitutions
            && text.contains('[')
            && !crate::depth_guard::MAX_BRACKET_TEXT_DEPTH.exceeded(depth)
        {
            let lifted = crate::word_subst::lifted_calls_in_value(text, self.config);
            for (_, expr) in crate::ssa::word_expressions(lifted, registry) {
                names.extend(self.scan_expression_at(&expr, registry, depth + 1));
            }
        }
        names
    }

    /// Every name a block's terminator reads or may read. SSA places its phis
    /// by these, so each use the def-use chains give a terminator is here too.
    pub(crate) fn scan_terminator(
        &mut self,
        terminator: Option<&crate::cfg::Terminator>,
        registry: &CommandRegistry,
    ) -> BTreeSet<String> {
        use crate::cfg::Terminator;
        match terminator {
            Some(Terminator::Branch { condition, .. }) => self.scan_expression(condition, registry),
            Some(Terminator::Return { value, expr, .. }) => {
                let mut names = value.as_deref().map_or_else(BTreeSet::new, |value| {
                    self.scan_expression_word(value, registry, 0)
                });
                if let Some(expr) = expr {
                    names.extend(self.scan_expression(expr, registry));
                }
                names
            }
            _ => BTreeSet::new(),
        }
    }

    /// Shared cache lookup/insert for both scan modes.
    fn scan_cached(
        &mut self,
        source: &str,
        registry: &CommandRegistry,
        quoted_body: bool,
    ) -> BTreeSet<String> {
        let key: CacheKey = (source.to_owned(), quoted_body, self.config);

        // Check cache.
        if let Some(cached) = self.cache.get(&key) {
            let result = cached.clone();
            // Move to end of LRU order.
            self.order.retain(|k| k != &key);
            self.order.push_back(key);
            return result;
        }

        let mode = if quoted_body {
            ScanMode::Value
        } else {
            ScanMode::Script
        };
        let result = scan_tokens(source, registry, self.options, mode, self.config, 0);

        // Insert into cache.
        self.cache.insert(key.clone(), result.clone());
        self.order.push_back(key);

        // Evict oldest if over capacity.
        while self.cache.len() > self.cache_size {
            if let Some(oldest) = self.order.pop_front() {
                self.cache.remove(&oldest);
            }
        }

        result
    }

    /// Drop all cached results.
    pub fn clear_cache(&mut self) {
        self.cache.clear();
        self.order.clear();
    }
}

fn query_observes_name(operand: &ExprNode, name: &str, reading: ConditionReading<'_>) -> bool {
    let ExprNode::Command { text, .. } = operand else {
        return false;
    };
    // A query under a computed key (`[info exists a($k)]`) observes its
    // array and every element of it, the names a read under that key reads
    // once the SSA fans it over the elements it knows (S14).
    trusted_existence_query(text, reading).is_some_and(|(query, _)| {
        (query == name && !query.contains(['$', '[']))
            || crate::ir_helpers::existence_query_key_array(&query, reading.registry).is_some_and(
                |array| {
                    array == name
                        || crate::naming::element_key(name)
                            .is_some_and(|element| element.array() == array)
                },
            )
    })
}

/// Whether an expression uses only builtin operators between its operands.
/// A math-function application can dispatch to a Tcl procedure.
pub(crate) fn condition_has_builtin_operators(node: &ExprNode, depth: u32) -> bool {
    if crate::depth_guard::MAX_EXPR_NODE_DEPTH.exceeded(depth) {
        return false;
    }
    let builtin = |node| condition_has_builtin_operators(node, depth + 1);
    match node {
        ExprNode::Binary { left, right, .. } => builtin(left) && builtin(right),
        ExprNode::Unary { operand, .. } => builtin(operand),
        ExprNode::Ternary {
            condition,
            true_branch,
            false_branch,
        } => builtin(condition) && builtin(true_branch) && builtin(false_branch),
        ExprNode::Call { .. } | ExprNode::Raw { .. } | ExprNode::CompiledWord { .. } => false,
        _ => true,
    }
}

/// Visit reachable operands in evaluation order. The callback's second
/// argument marks operands reached only on some outcomes of a condition.
/// A branch node visited as a leaf indicates a recursion-limit hit.
pub(crate) fn visit_expression_operands<'a>(
    expr: &'a ExprNode,
    policy: FoldPolicy,
    visit: &mut impl FnMut(&'a ExprNode, bool),
) {
    visit_expression_operands_with(expr, policy, false, &mut |operand, conditional| {
        visit(operand, conditional);
        false
    });
}

/// Visit operands reached before a proven evaluation error. The caller can
/// return `true` when a visited operand itself must complete with an error.
pub(crate) fn visit_expression_operands_before_error<'a>(
    expr: &'a ExprNode,
    policy: FoldPolicy,
    visit: &mut impl FnMut(&'a ExprNode, bool) -> bool,
) {
    visit_expression_operands_with(expr, policy, true, visit);
}

fn visit_expression_operands_with<'a>(
    expr: &'a ExprNode,
    policy: FoldPolicy,
    stop_at_error: bool,
    visit: &mut impl FnMut(&'a ExprNode, bool) -> bool,
) {
    walk_expression_paths(expr, policy, stop_at_error, &mut |step| match step {
        ExpressionStep::Operand {
            node, conditional, ..
        } => visit(node, conditional),
        _ => false,
    });
}

/// The ordered operand walk can expose alternative ternary paths to callers
/// tracking changes between reads. Operand callbacks can report certain errors.
#[derive(Clone, Copy)]
pub(crate) enum ExpressionStep<'a> {
    Operand {
        node: &'a ExprNode,
        bound: bool,
        conditional: bool,
    },
    MathCall {
        function: &'a str,
        arity: usize,
        conditional: bool,
    },
    Fork {
        condition: &'a ExprNode,
    },
    Alternate {
        completes: bool,
    },
    Merge {
        completes: bool,
    },
    /// The right side of `&&` or `||`, which runs where `left` is `required`.
    Rhs {
        left: &'a ExprNode,
        required: bool,
    },
    /// `node`, whose right side has run on some path.
    ShortCircuit {
        node: &'a ExprNode,
        right: &'a ExprNode,
        required: bool,
    },
}

/// Visit reachable operands and math function invocations in evaluation order.
pub(crate) fn visit_expression_steps<'a>(
    expr: &'a ExprNode,
    policy: FoldPolicy,
    visit: &mut impl FnMut(ExpressionStep<'a>),
) {
    walk_expression_paths(expr, policy, false, &mut |step| {
        visit(step);
        false
    });
}

pub(crate) fn visit_expression_paths_before_error<'a>(
    expr: &'a ExprNode,
    policy: FoldPolicy,
    visit: &mut impl FnMut(ExpressionStep<'a>) -> bool,
) {
    walk_expression_paths(expr, policy, true, visit);
}

fn walk_expression_paths<'a>(
    expr: &'a ExprNode,
    policy: FoldPolicy,
    stop_at_error: bool,
    visit: &mut impl FnMut(ExpressionStep<'a>) -> bool,
) {
    ExpressionWalk {
        policy,
        place: None,
        stop_at_error,
    }
    .visit(expr, false, false, 0, visit);
}

struct ExpressionWalk<'a> {
    policy: FoldPolicy,
    place: Option<PlaceBindings<'a>>,
    stop_at_error: bool,
}

impl ExpressionWalk<'_> {
    fn visit<'a>(
        &self,
        node: &'a ExprNode,
        bound: bool,
        conditional: bool,
        depth: u32,
        visit: &mut impl FnMut(ExpressionStep<'a>) -> bool,
    ) -> ExpressionSuccess {
        use ExpressionSuccess::{NoValue, Unknown};

        if crate::depth_guard::MAX_EXPR_NODE_DEPTH.exceeded(depth) {
            visit(ExpressionStep::Operand {
                node,
                bound: false,
                conditional: true,
            });
            return Unknown;
        }
        let descend = |operand, bound, conditional, visit: &mut _| {
            self.visit(operand, bound, conditional, depth + 1, visit)
        };
        match node {
            ExprNode::Binary { op, left, right } => self.visit_binary(
                node,
                (*op, left, right),
                bound,
                conditional,
                depth + 1,
                visit,
            ),
            ExprNode::Ternary {
                condition,
                true_branch,
                false_branch,
            } => self.visit_ternary(
                [condition, true_branch, false_branch],
                bound,
                conditional,
                depth + 1,
                visit,
            ),
            ExprNode::Unary { op, operand } => {
                let outcome = descend(operand, bound, conditional, visit);
                if self.stop_at_error && op.yields_boolean() {
                    outcome.as_condition(operand, self.policy).negate()
                } else if outcome == NoValue {
                    NoValue
                } else {
                    Unknown
                }
            }
            ExprNode::Call { function, args, .. } => {
                let mut bound = bound;
                for arg in args {
                    if descend(arg, bound, conditional, visit) == NoValue {
                        return NoValue;
                    }
                    bound = self.bound_after(arg, bound, None);
                }
                visit(ExpressionStep::MathCall {
                    function,
                    arity: args.len(),
                    conditional,
                });
                Unknown
            }
            // A compound operand can change the binding during its own
            // substitution. Preserve the proof only for stable operands.
            _ => {
                if visit(ExpressionStep::Operand {
                    node,
                    bound: self.bound_after(node, bound, None),
                    conditional,
                }) {
                    NoValue
                } else {
                    Unknown
                }
            }
        }
    }

    fn visit_binary<'a>(
        &self,
        node: &'a ExprNode,
        (op, left, right): (crate::expr_ast::BinOp, &'a ExprNode, &'a ExprNode),
        bound: bool,
        conditional: bool,
        depth: u32,
        visit: &mut impl FnMut(ExpressionStep<'a>) -> bool,
    ) -> ExpressionSuccess {
        use ExpressionSuccess::{NoValue, Truth, Unknown};

        let left_outcome = self.visit(left, bound, conditional, depth, visit);
        if left_outcome == NoValue {
            return NoValue;
        }
        let required = short_circuit_rhs(op);
        let decision = required.and_then(|_| self.condition_truth(left_outcome, left));
        if let Some(decision) = decision
            && Some(decision) != required
        {
            return Truth(decision);
        }
        let skipped = required
            .filter(|_| self.stop_at_error && decision.is_none())
            .inspect(|&required| {
                visit(ExpressionStep::Rhs { left, required });
            });
        let right_outcome = self.visit(
            right,
            self.bound_after(left, bound, required),
            conditional || (required.is_some() && decision.is_none()),
            depth,
            visit,
        );
        if let Some(required) = skipped {
            visit(ExpressionStep::ShortCircuit {
                node,
                right,
                required,
            });
        }
        if !self.stop_at_error {
            return Unknown;
        }
        if let Some(required) = required {
            let outcome = right_outcome.as_condition(right, self.policy);
            return if decision.is_some() {
                outcome
            } else {
                outcome.either(Truth(!required))
            };
        }
        if right_outcome == NoValue || literal_arithmetic_raises(node, self.policy) {
            NoValue
        } else {
            Unknown
        }
    }

    fn visit_ternary<'a>(
        &self,
        [condition, true_branch, false_branch]: [&'a ExprNode; 3],
        bound: bool,
        conditional: bool,
        depth: u32,
        visit: &mut impl FnMut(ExpressionStep<'a>) -> bool,
    ) -> ExpressionSuccess {
        use ExpressionSuccess::{NoValue, Unknown};

        let condition_outcome = self.visit(condition, bound, conditional, depth, visit);
        if condition_outcome == NoValue {
            return NoValue;
        }
        let decision = self.condition_truth(condition_outcome, condition);
        let branches = self.stop_at_error && decision.is_none();
        if branches {
            visit(ExpressionStep::Fork { condition });
        }
        let mut result = NoValue;
        for (outcome, arm) in [(true, true_branch), (false, false_branch)] {
            if decision == Some(!outcome) {
                continue;
            }
            let arm_outcome = self.visit(
                arm,
                self.bound_after(condition, bound, Some(outcome)),
                conditional || decision.is_none(),
                depth,
                visit,
            );
            if branches {
                let completes = arm_outcome != NoValue;
                visit(if outcome {
                    ExpressionStep::Alternate { completes }
                } else {
                    ExpressionStep::Merge { completes }
                });
            }
            if self.stop_at_error {
                result = result.either(arm_outcome.as_condition(arm, self.policy));
            }
        }
        if self.stop_at_error { result } else { Unknown }
    }

    fn condition_truth(&self, outcome: ExpressionSuccess, node: &ExprNode) -> Option<bool> {
        if self.stop_at_error {
            outcome.as_condition(node, self.policy).truth()
        } else {
            constant_condition(node, self.policy)
        }
    }

    fn bound_after(&self, node: &ExprNode, bound: bool, outcome: Option<bool>) -> bool {
        let Some(place) = &self.place else {
            return false;
        };
        if !bound && outcome.is_none() {
            return false;
        }
        let binding = place.of(node);
        (bound && binding.stable)
            || outcome.is_some_and(|outcome| {
                if outcome {
                    binding.on_true
                } else {
                    binding.on_false
                }
            })
    }
}

/// The variable name a `TokenType::Var` token contributes, per
/// `options.element_qualified`, or `None` for a degenerate/empty name.
fn var_token_name(source_map: &SourceMap, tok: &Token, options: VarScanOptions) -> Option<String> {
    let text = source_map.token_text(*tok);
    // The `${…}` brace form substitutes nothing inside, so its content is the
    // variable's literal name — `${$n}` reads the variable *called* `$n`, and
    // `${arr($i)}` the element whose key is the two characters `$i` (tclsh
    // 9.0.4 / 8.6.14: `set {$n} v; set ${$n}` → `can't read "v"`, i.e. it read
    // `$n` and got `v`).  The sigil-stripped token text can't show that; the
    // raw span keeps the `${` prefix.  Applies to both naming modes — dropping
    // the `$` in the base-name mode would key the read on `n`.
    let braced = source_map.text(tok.span).starts_with("${");
    let name = if options.element_qualified {
        crate::naming::element_var_name_braced(text, braced)
    } else {
        crate::naming::normalise_var_name_braced(text, braced)
    };
    (!name.is_empty()).then(|| name.to_owned())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ScanMode {
    Value,
    Script,
    ArrayIndex,
}

/// Scan `source` for `Var`/`Cmd` tokens, recursing into every `[…]`
/// substitution found.
///
/// `mode` selects how `source` itself is tokenised:
///
/// - `Value` and `ArrayIndex` — *value body* mode: `source` is extracted word/value
///   text whose own enclosing quotes (if any) were stripped by whatever
///   produced it, so it's tokenised via [`Lexer::as_quoted_body`] — no
///   top-level word-splitting/brace-quoting, since a `{`/`}` here is
///   ordinary literal content, not a fresh word boundary
///   (`set s "prefix {$vroot} suffix"` — the value word's `{$vroot}`
///   is an ordinary substitution, exactly like a bare `$x` beside it,
///   because braces have no grouping meaning *inside* an already-open
///   quoted string; re-tokenising the extracted text with ordinary
///   top-level rules instead mis-read it as a fresh, non-substituting
///   brace-quoted word).
/// - `Script` — *command words* mode: `source` is a nested `[…]`
///   substitution's own inner content, itself a fresh Tcl command, so
///   ordinary top-level word-splitting/brace-quoting rules apply (Tcl
///   really does treat e.g. `[foo {$bar}]`'s `{$bar}` as a literal,
///   non-substituting argument — tclsh-verified).
///
/// Every `[…]` substitution found, in *either* mode, recurses in command-
/// words mode. A value body names no variable at its outer level, even where
/// it spells a command: `puts "set x"` reads nothing.
fn scan_tokens(
    source: &str,
    registry: &CommandRegistry,
    options: VarScanOptions,
    mode: ScanMode,
    config: LexerConfig,
    depth: u32,
) -> BTreeSet<String> {
    let mut vars_found = BTreeSet::new();
    if crate::depth_guard::MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
        vars_found.extend(
            names_after_dollars(source)
                .map(|name| crate::naming::element_var_name_braced(name, false).to_string()),
        );
        return vars_found;
    }
    let source_map = SourceMap::new(source);
    let mut lexer = Lexer::with_config(source, config);
    if mode != ScanMode::Script {
        lexer = lexer.as_quoted_body();
    }

    let Ok(tokens) = lexer.tokenise_all() else {
        return vars_found;
    };

    for tok in &tokens {
        match tok.kind {
            TokenType::Var => {
                if let Some(name) = var_token_name(&source_map, tok, options) {
                    vars_found.insert(name);
                }
                if !source_map.text(tok.span).starts_with("${")
                    && let Some((_, index)) =
                        crate::naming::split_element_ref(source_map.token_text(*tok))
                {
                    vars_found.extend(scan_tokens(
                        index,
                        registry,
                        options,
                        ScanMode::ArrayIndex,
                        config,
                        depth + 1,
                    ));
                }
            }
            TokenType::Cmd if options.recurse_cmd_substitutions => {
                let text = source_map.token_text(*tok);
                if !text.is_empty() {
                    vars_found.extend(scan_tokens(
                        text,
                        registry,
                        options,
                        ScanMode::Script,
                        config,
                        depth + 1,
                    ));
                }
            }
            // `JimTcl`'s `$(…)`. Its body is an *expression*, not a nested
            // script, so its `$x` reads belong to the enclosing word exactly
            // as `$x` in a quoted word would — hence no
            // `recurse_cmd_substitutions` gate, which is about `[…]`.
            // Without this arm a variable read only inside `$(…)` is invisible
            // to every unused/rename/reference consumer.
            TokenType::ExprSugar => {
                let text = source_map.token_text(*tok);
                if !text.is_empty() {
                    vars_found.extend(scan_tokens(
                        text,
                        registry,
                        options,
                        ScanMode::Script,
                        config,
                        depth + 1,
                    ));
                }
            }
            _ => {}
        }
    }

    if options.include_var_read_roles && mode == ScanMode::Script {
        let role_vars = scan_var_read_role_names(
            source,
            registry,
            options.include_reads_before_write,
            options.element_qualified,
            config,
        );
        vars_found.extend(role_vars);
    }

    vars_found
}

/// Extract variable names from `ArgRole::VarRead` positions in commands.
///
/// This is a standalone function (not cached) that tokenises a script,
/// segments it into commands, and queries the registry for which argument
/// positions hold variable-read references.
fn scan_var_read_role_names(
    source: &str,
    registry: &CommandRegistry,
    include_rmw: bool,
    element_qualified: bool,
    config: LexerConfig,
) -> BTreeSet<String> {
    let mut result = BTreeSet::new();
    let source_map = SourceMap::new(source);
    let lexer = Lexer::with_config(source, config);

    let Ok(tokens) = lexer.tokenise_all() else {
        return result;
    };

    // Segment into commands by splitting on EOL/EOF.  Each word carries its
    // token text, its spelling as the segmenter gives it (a substitution keeps
    // its `$` / `[…]`), and whether it is a *brace-quoted literal* — a single
    // `Str` token, the one word form Tcl leaves entirely unsubstituted, so
    // `unset {$n}` names the variable literally called `$n` rather than
    // reading `n`.
    let mut words: Vec<ScannedWord> = Vec::new();
    let mut prev_is_sep = true;

    let flush = |words: &mut Vec<ScannedWord>, result: &mut BTreeSet<String>| {
        if words.is_empty() {
            return;
        }
        let cmd_name = &words[0].text;
        let names: Vec<Cow<'_, str>> = words[1..].iter().map(ScannedWord::name).collect();
        let args: Vec<&str> = names.iter().map(AsRef::as_ref).collect();
        let mut read_idx: Vec<usize> =
            registry.arg_indices_for_role(cmd_name, &args, ArgRole::VarRead);
        // A read-modify-write command (`incr` / `append` / `lappend`) reads
        // its `VarWrite` target's prior value, so report it as a read too.
        if include_rmw
            && registry
                .invocation_traits(cmd_name, &args, None)
                .contains(tcl_registry::Traits::READS_BEFORE_WRITE)
        {
            read_idx.extend(registry.arg_indices_for_role(cmd_name, &args, ArgRole::VarWrite));
        }
        for idx in read_idx {
            if idx < args.len() {
                // A name whose key alone substitutes reads some element of
                // its array, not the element the token text spells (`a($k)`
                // is not `a(k)`), so it reads the array, which the SSA fans
                // over its known elements as it does for `$a($k)` (#2268).
                // A brace-quoted word substitutes nothing: `{a($k)}` is the
                // element whose key is the two characters `$k`.
                if !words[idx + 1].braced
                    && let Some(array) = crate::naming::element_key(&words[idx + 1].spelt)
                        .and_then(crate::naming::ElementKey::computed_array)
                {
                    result.insert(array.to_owned());
                    continue;
                }
                let braced = words[idx + 1].braced;
                // A computed name (`[pick]`, `b[pick]`) is not the text of the
                // command that computes it.
                if !braced && crate::dynamic_names::names_a_dynamic_variable(&words[idx + 1].spelt)
                {
                    continue;
                }
                let name = if element_qualified {
                    crate::naming::element_var_name_braced(args[idx], braced)
                } else {
                    crate::naming::normalise_var_name_braced(args[idx], braced)
                };
                if !name.is_empty() {
                    result.insert(name.to_owned());
                }
            }
        }
    };

    for tok in &tokens {
        match tok.kind {
            TokenType::Eol | TokenType::Eof => {
                flush(&mut words, &mut result);
                words.clear();
                prev_is_sep = true;
            }
            TokenType::Sep | TokenType::Comment => {
                prev_is_sep = true;
            }
            _ => {
                let text = source_map.token_text(*tok);
                let spelt = crate::segmenter::word_piece(&source_map, *tok);
                if !prev_is_sep && let Some(last) = words.last_mut() {
                    last.text.push_str(text);
                    last.spelt.push_str(&spelt);
                    // A second token in the word means it is not a single
                    // brace-quoted literal.
                    last.braced = false;
                } else {
                    words.push(ScannedWord {
                        text: text.to_owned(),
                        spelt,
                        braced: tok.kind == TokenType::Str,
                    });
                }
                prev_is_sep = false;
            }
        }
    }
    flush(&mut words, &mut result);
    result
}

/// One word of a command [`scan_var_read_role_names`] segments.
struct ScannedWord {
    /// The tokens' text run together, which drops a substitution's `$`.
    text: String,
    /// The word as the segmenter spells it.
    spelt: String,
    braced: bool,
}

impl ScannedWord {
    /// The word's text, or the plain name it spells with character codes.
    fn name(&self) -> Cow<'_, str> {
        if self.braced {
            return Cow::Borrowed(&self.text);
        }
        crate::naming::decoded_identifier(&self.text)
            .map_or(Cow::Borrowed(self.text.as_str()), Cow::Owned)
    }
}

/// Extract variable names from Tcl words without caching.
///
/// Convenience function that creates a temporary scanner, scans the
/// text, and returns the result. For repeated scanning, prefer
/// creating a [`VarReferenceScanner`] and reusing it.
#[must_use]
pub fn vars_in_word(text: &str, registry: &CommandRegistry) -> BTreeSet<String> {
    let mut scanner = VarReferenceScanner::for_registry(
        VarScanOptions {
            include_var_read_roles: true,
            recurse_cmd_substitutions: true,
            include_reads_before_write: false,
            element_qualified: false,
        },
        registry,
    );
    let mut names = scanner.scan_word(text, registry);
    names.extend(scanner.names_read_if_run(text, registry));
    names
}

/// Extract variable names from an expression AST node, reading any `Raw`
/// operand text under the document's own lexer `grammar`.
///
/// Delegates to
/// [`ExprNode::vars_with_grammar()`](crate::expr_ast::ExprNode::vars_with_grammar).
#[must_use]
pub fn vars_in_expr(
    expr: &crate::expr_ast::ExprNode,
    grammar: tcl_dialect::LexerGrammar,
) -> BTreeSet<String> {
    expr.vars_with_grammar(grammar).into_iter().collect()
}

/// Which text [`collect_ref_forms`] reads, and whether an array index's own
/// reads are forms too.
#[derive(Clone, Copy)]
enum RefForms {
    /// Command words, an index kept only as its element's suffix.
    Script,
    /// Command words inside a [`RefForms::Value`].
    ValueScript,
    /// A substituted word's text, where `{` groups nothing.
    Value,
}

/// Every name that follows a `$` in text nested too deeply to tokenise. It may
/// name a literal's text too, which keeps a store and never loses a read.
pub(crate) fn names_after_dollars(text: &str) -> impl Iterator<Item = &str> {
    text.split('$').skip(1).filter_map(|rest| {
        let name = rest.strip_prefix('{').map_or_else(
            || {
                let end = rest
                    .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == ':'))
                    .unwrap_or(rest.len());
                &rest[..end]
            },
            |braced| braced.split('}').next().unwrap_or(braced),
        );
        (!name.is_empty()).then_some(name)
    })
}

fn collect_ref_forms(
    text: &str,
    out: &mut Vec<(String, bool)>,
    config: LexerConfig,
    mode: RefForms,
    depth: u32,
) {
    if text.is_empty() {
        return;
    }
    if crate::depth_guard::MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
        out.extend(names_after_dollars(text).map(|name| (name.to_owned(), false)));
        return;
    }
    let source_map = SourceMap::new(text);
    let mut lexer = Lexer::with_config(text, config);
    if matches!(mode, RefForms::Value) {
        lexer = lexer.as_quoted_body();
    }
    let Ok(tokens) = lexer.tokenise_all() else {
        return;
    };
    for tok in &tokens {
        match tok.kind {
            TokenType::Var => {
                // The lexer ended the reference, and `token_text` drops its
                // `$` / `${` decoration, so the remainder *is* the form, any
                // `(idx)` suffix kept. Stripping a further sigil would remove
                // one that belongs to the name itself: `${$n}` reads the
                // variable literally called `$n`. The `${…}` form's content
                // is literal, which the flag carries so consumers do not
                // re-normalise it either.
                let braced = source_map.text(tok.span).starts_with("${");
                let form = source_map.token_text(*tok);
                if !form.is_empty() {
                    out.push((form.to_owned(), braced));
                }
                if !braced
                    && !matches!(mode, RefForms::Script)
                    && let Some((_, index)) = crate::naming::split_element_ref(form)
                {
                    collect_ref_forms(index, out, config, RefForms::Value, depth + 1);
                }
            }
            // `ExprSugar` is `JimTcl`'s `$(…)`. Its body is an *expression*
            // rather than a nested script, but either way the reference forms
            // inside it are read by the enclosing word, so both recurse.
            TokenType::Cmd | TokenType::ExprSugar => {
                let inner = source_map.token_text(*tok);
                if !inner.is_empty() {
                    let inner_mode = match mode {
                        RefForms::Script => RefForms::Script,
                        RefForms::Value | RefForms::ValueScript => RefForms::ValueScript,
                    };
                    collect_ref_forms(inner, out, config, inner_mode, depth + 1);
                }
            }
            _ => {}
        }
    }
}

/// Return the *full* variable-reference forms read in *text* — keeping the
/// array-index suffix that [`VarReferenceScanner`] normalises away.
///
/// `$a` → `"a"`, `$a(k)` → `"a(k)"`, `$state($whom)` → `"state($whom)"`.
/// Recurses into `[...]` command substitutions.  Unlike the name-set scanners,
/// this preserves enough structure for `var_resolve::resolve_place` to
/// distinguish a scalar from an array element from a dynamic ref.
/// `config` is the document's own [`LexerConfig`], so the `$`/`[…]`
/// boundaries this reports are the ones the document's grammar draws.
#[must_use]
pub fn scan_var_ref_forms_with_config(text: &str, config: LexerConfig) -> Vec<String> {
    scan_var_ref_forms_braced_with_config(text, config)
        .into_iter()
        .map(|(f, _)| f)
        .collect()
}

/// [`scan_var_ref_forms_with_config`], also reporting whether each reference used the
/// `${…}` **brace form**, whose content is a literal name — `${$n}` reads the
/// variable called `$n`, `${arr($i)}` the element whose key is the two
/// characters `$i`.
///
/// A consumer that canonicalises the form must pass the flag on to
/// [`crate::naming::element_var_name_braced`] rather than re-stripping a `$`
/// that is part of the name.
/// `config` is the document's own [`LexerConfig`].
#[must_use]
pub fn scan_var_ref_forms_braced_with_config(
    text: &str,
    config: LexerConfig,
) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    collect_ref_forms(
        text,
        &mut out,
        config.nested().normalized(),
        RefForms::Script,
        0,
    );
    out
}

/// Every reference a substituted word reads, given its text without the
/// quotes: [`scan_var_ref_forms_braced_with_config`]'s forms, and those in the
/// index of each `$name(index)`.
pub(crate) fn substituted_ref_forms(text: &str, config: LexerConfig) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    collect_ref_forms(
        text,
        &mut out,
        config.nested().normalized(),
        RefForms::Value,
        0,
    );
    out
}

/// Return the inner text of every top-level `[...]` command substitution in
/// *text* (without the surrounding brackets), those in the index of a
/// `$name(index)` and in Jim's `$(…)` included.  Used by the place bridge to
/// recover the reads of commands nested in an argument word.
/// `config` is the document's own [`LexerConfig`], so the `[…]` boundaries it
/// reports are the ones the document's grammar draws.
#[must_use]
pub fn command_subst_texts_with_config(text: &str, config: LexerConfig) -> Vec<String> {
    let mut out = Vec::new();
    collect_command_substs(text, config.nested().normalized(), 0, &mut out);
    out
}

fn collect_command_substs(text: &str, config: LexerConfig, depth: u32, out: &mut Vec<String>) {
    if !text.contains('[') {
        return;
    }
    if crate::depth_guard::MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
        // Too deep to split: the whole index stands for whatever it runs.
        out.push(text.to_owned());
        return;
    }
    let source_map = SourceMap::new(text);
    let Ok(tokens) = Lexer::with_config(text, config).tokenise_all() else {
        return;
    };
    for tok in &tokens {
        if tok.kind == TokenType::Var
            && let Some(index) = crate::word_subst::var_index(text, *tok, config)
        {
            collect_command_substs(&text[index], config, depth + 1, out);
        }
        if tok.kind == TokenType::Cmd {
            let inner = source_map.token_text(*tok);
            if !inner.is_empty() {
                out.push(inner.to_owned());
            }
        } else if tok.kind == TokenType::ExprSugar {
            collect_command_substs(source_map.token_text(*tok), config, depth + 1, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_registry() -> CommandRegistry {
        CommandRegistry::build_default()
    }

    #[test]
    fn scan_simple_var() {
        let reg = default_registry();
        let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
        let vars = scanner.scan_word("$x", &reg);
        assert!(vars.contains("x"), "should find $x; got {vars:?}");
    }

    fn scan_var_ref_forms_cfg(text: &str) -> Vec<String> {
        scan_var_ref_forms_with_config(text, LexerConfig::default())
    }

    fn command_subst_texts_cfg(text: &str) -> Vec<String> {
        command_subst_texts_with_config(text, LexerConfig::default())
    }

    #[test]
    fn a_command_in_a_deeply_nested_index_is_still_reported() {
        let depth = 100_000;
        let text = format!("{}[incr n]{}", "$a(".repeat(depth), ")".repeat(depth));
        let texts = command_subst_texts_cfg(&text);
        assert!(texts.iter().any(|text| text.contains("incr n")));
    }

    #[test]
    fn a_read_in_a_deeply_nested_index_is_still_reported_3337() {
        let config = LexerConfig::default();
        let depth = 100_000;
        let text = format!("{}$k${{j}}{}", "$a(".repeat(depth), ")".repeat(depth));
        let forms = substituted_ref_forms(&text, config);
        for name in ["k", "j"] {
            assert!(forms.iter().any(|(form, _)| form == name), "{name}");
        }
        let mut scanner = VarReferenceScanner::with_config(VarScanOptions::default(), config);
        let names = scanner.scan_word(&text, &default_registry());
        assert!(names.contains("k") && names.contains("j"));
    }

    #[test]
    fn scan_var_ref_forms_keeps_array_index() {
        // Unlike the name scanner, forms preserve the `(idx)` suffix.
        assert_eq!(scan_var_ref_forms_cfg("$a(k)"), vec!["a(k)".to_owned()]);
        assert_eq!(scan_var_ref_forms_cfg("${a(k)}"), vec!["a(k)".to_owned()]);
        assert_eq!(scan_var_ref_forms_cfg("$x"), vec!["x".to_owned()]);
        assert_eq!(
            scan_var_ref_forms_cfg("$x + $a($i)"),
            vec!["x".to_owned(), "a($i)".to_owned()]
        );
        // recurses into command substitutions
        assert_eq!(scan_var_ref_forms_cfg("[foo $b]"), vec!["b".to_owned()]);
    }

    #[test]
    fn local_scans_normalize_offsets_bom_and_keep_jim_grammar() {
        let config = LexerConfig {
            base_offset: 91,
            base_line: 7,
            base_col: 13,
            leading_bom: tcl_lexer::LeadingBom::Skip,
            ..LexerConfig::for_dialect("jim")
        };
        assert_eq!(
            scan_var_ref_forms_with_config("$($a)", config),
            vec!["a".to_owned()]
        );

        let scanner = VarReferenceScanner::with_config(VarScanOptions::default(), config);
        assert_eq!(scanner.lexer_config().base_offset, 0);
        assert_eq!(scanner.lexer_config().base_line, 0);
        assert_eq!(scanner.lexer_config().base_col, 0);
        assert_eq!(
            scanner.lexer_config().leading_bom,
            tcl_lexer::LeadingBom::Content
        );
        assert_eq!(
            scanner.lexer_config().var_syntax,
            tcl_dialect::VarSyntax::Jim
        );
    }

    #[test]
    fn command_subst_texts_extracts_inner() {
        assert_eq!(
            command_subst_texts_cfg("foo [bar $x] baz"),
            vec!["bar $x".to_owned()]
        );
        assert!(command_subst_texts_cfg("no subst here").is_empty());
    }

    #[test]
    fn scan_multiple_vars() {
        let reg = default_registry();
        let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
        // Use unbraced expression so $a and $b are tokenised as VAR.
        let vars = scanner.scan_script("set result [expr $a + $b]", &reg);
        assert!(vars.contains("a"), "should find $a; got {vars:?}");
        assert!(vars.contains("b"), "should find $b; got {vars:?}");
    }

    #[test]
    fn scan_braced_var() {
        let reg = default_registry();
        let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
        let vars = scanner.scan_word("${name}", &reg);
        assert!(vars.contains("name"), "should find ${{name}}");
    }

    #[test]
    fn scan_array_var() {
        let reg = default_registry();
        let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
        let vars = scanner.scan_word("$arr(idx)", &reg);
        assert!(vars.contains("arr"), "should find array base name");
    }

    /// S14: a condition whose only read of a literal element is the
    /// computed-key existence query that reads its whole array guards that
    /// element, as the query reads nothing that raises; the SSA fans the
    /// query's read of `a` over `a(j)` when a later statement reads `a(j)`.
    /// A whole-array read that is no query stays no read of the element.
    #[test]
    fn a_computed_key_query_guards_the_elements_it_fans_over() {
        let registry = default_registry();
        let trusted = |_: &str| true;
        let reading = crate::tcl_expr_eval::ConditionReading {
            registry: &registry,
            config: tcl_lexer::LexerConfig::default(),
            policy: crate::tcl_expr_eval::FoldPolicy::from_registry(&registry),
            trusted: &trusted,
        };
        let mut scanner = VarReferenceScanner::new(VarScanOptions {
            include_var_read_roles: true,
            element_qualified: true,
            ..Default::default()
        });
        let guards = |scanner: &mut VarReferenceScanner, condition: &str, name: &str| {
            let expr = crate::expr_parser::parse_expr(condition, None);
            scanner.expression_guards_read(&expr, name, reading)
        };
        for name in ["a", "a(j)"] {
            assert!(guards(&mut scanner, "[info exists a($k)]", name), "{name}");
        }
        assert!(!guards(&mut scanner, "[info exists b($k)]", "a(j)"));
        assert!(!guards(&mut scanner, "[info exists ::a($k)]", "::a(j)"));
        assert!(!guards(&mut scanner, "[array size a]", "a(j)"));
    }

    /// #2268: a name-role read under a computed key reads the array, which
    /// the SSA fans over its known elements, as `$a($k)` does; it never names
    /// the element whose key is the substitution's own spelling.
    #[test]
    fn a_computed_key_name_role_read_reads_the_array() {
        let reg = default_registry();
        let mut scanner = VarReferenceScanner::new(VarScanOptions {
            include_var_read_roles: true,
            element_qualified: true,
            ..Default::default()
        });
        for word in [
            "[info exists a($k)]",
            "[info exists a(${k})]",
            "[info exists a([lindex x 0])]",
            "[set a($k)]",
            "$a($k)",
        ] {
            let vars = scanner.scan_word(word, &reg);
            assert!(vars.contains("a"), "{word}: {vars:?}");
            assert!(
                !vars.iter().any(|name| name.starts_with("a(")),
                "{word}: {vars:?}"
            );
        }
        // A computed key under a qualified base decides no array (S14).
        for word in ["[info exists ::env($k)]", "[info exists ns::a($k)]"] {
            let vars = scanner.scan_word(word, &reg);
            assert!(
                !vars.contains("::env") && !vars.contains("ns::a"),
                "{word}: {vars:?}"
            );
        }
        let literal = scanner.scan_word("[info exists a(y)]", &reg);
        assert!(literal.contains("a(y)"), "{literal:?}");
        // A brace-quoted name substitutes nothing: its key is `$k` itself.
        let braced = scanner.scan_word("[info exists {a($k)}]", &reg);
        assert!(!braced.contains("a"), "{braced:?}");
    }

    // A value-body word (a `set` value, a `foreach` list arg, …) may carry an
    // embedded `{…}` run that survived, as ordinary literal text, from an
    // originally double-quoted or bareword-concatenated source word — as in
    // tcllib's `modules/htmlparse/htmlparse.tcl`: `eval "$cmd {$vroot} {} {}
    // \{$html\}"`. Braces have no word-grouping meaning *inside* an
    // already-open quoted string (only `$`, `[`, `\`, and the closing quote
    // are special there), so `{$vroot}` is an ordinary substitution, exactly
    // like the bare `$cmd` beside it — tclsh9.0/8.6-verified.

    #[test]
    fn scan_word_finds_a_var_inside_braces_within_a_value_body() {
        // TP — the core case: `{$a}` survived from a double-quoted
        // source word, so `a` must be found, not swallowed as a
        // non-substituting brace-quoted word.
        let reg = default_registry();
        let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
        let vars = scanner.scan_word("prefix {$a} suffix $b $c", &reg);
        assert!(
            vars.contains("a"),
            "should find $a inside {{$a}}; got {vars:?}"
        );
        assert!(
            vars.contains("b"),
            "should still find bare $b; got {vars:?}"
        );
        assert!(
            vars.contains("c"),
            "should still find bare $c; got {vars:?}"
        );
    }

    #[test]
    fn scan_word_still_recurses_a_nested_command_substitution_inside_a_value_body() {
        // A genuine `[…]` substitution embedded in a value body still
        // recurses (tclsh9.0/8.6-verified: `set x 1; set s "pre [bar $x]
        // post"` reads `x`).
        let reg = default_registry();
        let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
        let vars = scanner.scan_word("pre [bar $x] post", &reg);
        assert!(
            vars.contains("x"),
            "should recurse into the nested [bar $x]; got {vars:?}"
        );
    }

    #[test]
    fn scan_word_keeps_brace_quoting_inside_a_nested_command_substitutions_own_words() {
        // TN — a nested `[…]` substitution's own content is a fresh Tcl
        // command: full word-splitting/brace-quoting rules apply there,
        // same as any top-level command (tclsh9.0/8.6-verified: `proc foo {a
        // b} {return "a=$a b=$b"}; puts [foo {$bar} world]` prints `a=$bar
        // b=world` — `{$bar}` is a literal, non-substituting argument, so
        // `bar` itself is never read).
        let reg = default_registry();
        let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
        let vars = scanner.scan_word("[foo {$bar} baz]", &reg);
        assert!(
            !vars.contains("bar"),
            "a nested command's own {{$bar}} argument must stay literal; got {vars:?}"
        );
    }

    #[test]
    fn scan_script_keeps_brace_quoting_in_a_genuine_script_body_issue_1024() {
        // TN twin of `scan_word_finds_a_var_inside_braces_within_a_value_body`
        // — same `{$x}` text, opposite answer, because a *script* body is
        // ordinary Tcl: its `{…}` is real brace-quoting, not literal text
        // that survived from an enclosing quoted word. tclsh8.6/9.0: `set x
        // GLOBALX; eval {set literal {$x}}; puts [set literal]` prints `$x`
        // — unsubstituted.
        let reg = default_registry();
        let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
        let vars = scanner.scan_script("set literal {$x}", &reg);
        assert!(
            !vars.contains("x"),
            "a script body's brace-quoted {{$x}} must stay literal; got {vars:?}"
        );
    }

    #[test]
    fn scan_script_still_finds_a_bare_substitution_in_a_script_body_issue_1024() {
        // TP guard for the same fix: dropping quoted-body mode must not
        // stop `scan_script` seeing ordinary substitutions.
        let reg = default_registry();
        let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
        let vars = scanner.scan_script("set copy $x\nputs [foo $y]", &reg);
        assert!(vars.contains("x"), "should find bare $x; got {vars:?}");
        assert!(
            vars.contains("y"),
            "should recurse into [foo $y]; got {vars:?}"
        );
    }

    #[test]
    fn scan_word_and_scan_script_cache_the_same_text_separately_issue_1024() {
        // The LRU key must carry the mode: the same source text has two
        // legitimate answers, and whichever ran first must not poison the
        // other.
        let reg = default_registry();
        let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
        let as_word = scanner.scan_word("set literal {$x}", &reg);
        let as_script = scanner.scan_script("set literal {$x}", &reg);
        assert!(
            as_word.contains("x"),
            "value-body mode substitutes {{$x}}; got {as_word:?}"
        );
        assert!(
            !as_script.contains("x"),
            "script mode must not inherit the cached value-body answer; got {as_script:?}"
        );
        // And the reverse order, on a fresh scanner.
        let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
        let as_script = scanner.scan_script("set literal {$x}", &reg);
        let as_word = scanner.scan_word("set literal {$x}", &reg);
        assert!(!as_script.contains("x"), "got {as_script:?}");
        assert!(as_word.contains("x"), "got {as_word:?}");
    }

    #[test]
    fn scan_no_recurse() {
        let reg = default_registry();
        let mut scanner = VarReferenceScanner::new(VarScanOptions {
            include_var_read_roles: false,
            recurse_cmd_substitutions: false,
            include_reads_before_write: false,
            element_qualified: false,
        });
        // With recursion off, $inner inside [cmd $inner] should NOT be found.
        let vars = scanner.scan_word("[set x $inner]", &reg);
        assert!(
            !vars.contains("inner"),
            "should not recurse into cmd substitution"
        );
    }

    #[test]
    fn scan_with_recurse() {
        let reg = default_registry();
        let mut scanner = VarReferenceScanner::new(VarScanOptions {
            include_var_read_roles: false,
            recurse_cmd_substitutions: true,
            include_reads_before_write: false,
            element_qualified: false,
        });
        let vars = scanner.scan_word("[set x $inner]", &reg);
        assert!(
            vars.contains("inner"),
            "should recurse into cmd substitution"
        );
    }

    #[test]
    fn cache_works() {
        let reg = default_registry();
        let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
        let vars1 = scanner.scan_word("$cached_var", &reg);
        let vars2 = scanner.scan_word("$cached_var", &reg);
        assert_eq!(vars1, vars2);
        assert_eq!(scanner.cache.len(), 1);
    }

    #[test]
    fn cache_eviction() {
        let reg = default_registry();
        let mut scanner = VarReferenceScanner::with_cache_size(VarScanOptions::default(), 2);
        scanner.scan_word("$a", &reg);
        scanner.scan_word("$b", &reg);
        scanner.scan_word("$c", &reg); // should evict $a
        assert_eq!(scanner.cache.len(), 2);
        assert!(
            !scanner.cache.contains_key(&(
                "$a".to_owned(),
                true,
                LexerConfig::default().nested().normalized(),
            )),
            "oldest entry should be evicted"
        );
    }

    #[test]
    fn empty_input() {
        let reg = default_registry();
        let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
        let vars = scanner.scan_word("", &reg);
        assert!(vars.is_empty());
    }

    #[test]
    fn no_vars() {
        let reg = default_registry();
        let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
        let vars = scanner.scan_word("hello world", &reg);
        assert!(vars.is_empty());
    }

    #[test]
    fn clear_cache() {
        let reg = default_registry();
        let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
        scanner.scan_word("$x", &reg);
        assert_eq!(scanner.cache.len(), 1);
        scanner.clear_cache();
        assert!(scanner.cache.is_empty());
    }

    #[test]
    fn vars_in_expr_test() {
        use crate::expr_ast::ExprNode;
        let expr = ExprNode::Var {
            text: "$x".into(),
            name: "x".into(),
            start: 0,
            end: 2,
        };
        let vars = vars_in_expr(&expr, tcl_dialect::LexerGrammar::default());
        assert!(vars.contains("x"));
    }
}
