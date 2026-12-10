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

//! IRULE3103 — suggest `*::path` / `*::query` over `*::uri`.
//!
//! Detects patterns where a developer uses a `*::uri` getter and then
//! decomposes the result manually, when a purpose-built `*::path` or
//! `*::query` command would be clearer, cheaper, and eligible for the
//! `-normalized` flag.
//!
//! Detected patterns (all at the IR / CFG / SCCP level):
//!
//! * `split $uri "?"` / `split $uri "&"`
//! * `[HTTP::uri] starts_with "/path"` (path-like operand, no `?`/`&`)
//! * `[HTTP::uri] ends_with ".html"` (path-like suffix)
//! * `[HTTP::uri] contains "&key="` (query-like operand)
//! * `[HTTP::uri] matches_glob "/api/*"` (path-like pattern)
//! * `[HTTP::uri] matches_glob "*&key=*"` (query-like pattern)
//! * `string match "/api/*" $uri`
//! * `string first "?" $uri` used for decomposition
//! * `URI::query [HTTP::uri]`
//! * `URI::query [HTTP::path]` with or without a parameter name
//! * `regexp {^/api/} [HTTP::uri]` and `regexp {^key=} [HTTP::uri]`
//! * a pattern switch whose known arms all match the same URI component
//!
//! `split`, `string first` and `string match` are known by the direct
//! route the registry resolves each call to, never by their spelling.
//! The pass also generalises to **any** `*::uri` command that has
//! sibling `*::path` and/or `*::query` commands in the registry.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use tcl_cmd_core::regex::RegexFlags;
use tcl_core_types::DiagCode;

use tcl_dialect::TclVersion;
use tcl_lexer::{SourceMap, Span};
use tcl_registry::hooks::LoweringHookId;
use tcl_registry::hover::OptionValue;
use tcl_registry::patterns::PatternType;
use tcl_registry::side_effects::SideEffectTarget;
use tcl_registry::value_transfer::{
    DomainFact, EvalRoute, Existence, FactView, NativeEvalId, SemanticsDeclaration,
};
use tcl_registry::{
    ArgRole, ByteArrayEffect, CommandRegistry, IntrinsicId, InvocationWord, InvocationWords,
    ResolvedInvocation, SemanticOperationId, Traits,
};

use crate::analyses::LatticeValue;
use crate::cfg::{BlockId, Function as CfgFunction, Terminator};
use crate::compilation_unit::ExistencePoint;
use crate::depth_guard::MAX_EXPR_NODE_DEPTH;
use crate::expr_ast::{BinOp, ExprNode, UnaryOp};
use crate::expr_parser::parse_expr;
use crate::ir::{CommandTokens, Statement, SwitchMode, WordExpr, WordPart};
use crate::irules_checks::{NORMALIZED_OPTION, supports_normalized_flag};
use crate::naming::normalise_var_name;
use crate::segmenter::segment_commands_with_offset_and_config;
use crate::ssa::{ConditionStart, Phi, SsaFunction, SsaStatement, Symbol, ValueKey, Version};
use crate::taint::{TaintWarning, is_irules_dialect};
use crate::tcl_expr_eval::{
    ExpressionSuccess, FoldPolicy, literal_arithmetic_raises, short_circuit_rhs,
};
use crate::value_shapes::{
    is_pure_var_ref, parse_command_substitution_with_config,
    parse_command_substitution_with_spans_and_config,
};

/// Maximum depth for backward SSA tracing (prevents infinite loops on
/// pathological phi chains).
const MAX_TRACE_DEPTH: tcl_core_types::RecursionLimit = tcl_core_types::RecursionLimit(12);

/// Work bound for a saved-path proof, including all incoming SSA definitions.
const MAX_PATH_SNAPSHOT_TRACE_STEPS: usize = 1024;
const MAX_NESTED_PATH_QUERY_DEPTH: u32 = 8;

/// Characters that indicate a query-string delimiter when literal.
const QUERY_CHARS: &[char] = &['?', '&'];

/// The decomposition a call runs, by the direct route the registry
/// resolves its words to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Decomposition {
    /// `split string ?splitChars?`.
    Split,
    /// `string first needleString haystackString ?startIndex?`.
    First,
    /// `string match ?-nocase? pattern string`.
    Match,
}

/// The decomposition `head args…` runs, resolved through the registry as
/// every analysis resolves it — `::split` and `split` alike — or `None` for
/// any other command.
fn decomposition(registry: &CommandRegistry, head: &str, args: &[String]) -> Option<Decomposition> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let (resolved, _) = crate::value_transfer::resolved_literal_semantics(registry, head, &words)?;
    match resolved.semantics()?.route() {
        EvalRoute::Direct {
            id: NativeEvalId::ListSplit,
        } => Some(Decomposition::Split),
        EvalRoute::Direct {
            id: NativeEvalId::StringFirst,
        } => Some(Decomposition::First),
        EvalRoute::Direct {
            id: NativeEvalId::StringMatch,
        } => Some(Decomposition::Match),
        _ => None,
    }
}

// URI family discovery

/// Map `uri_cmd → (path_cmd?, query_cmd?)` derived from the registry.
pub type UriFamilies = HashMap<String, (Option<String>, Option<String>)>;

/// Build the [`UriFamilies`] map from a command registry.
///
/// Scans the command registry for `*::uri` commands that have a
/// sibling `*::path` and/or `*::query` registered for the iRules
/// dialect.
#[must_use]
pub fn uri_families(registry: &CommandRegistry) -> UriFamilies {
    let mut all_names: HashSet<String> = HashSet::new();
    let irules = crate::environment_ingress::irules_context();
    for name in registry.command_names() {
        if let Some(spec) = registry.get(name)
            && irules.context().spec_available(spec)
        {
            all_names.insert(name.to_owned());
        }
    }

    let mut families: UriFamilies = HashMap::new();
    for uri in all_names.iter().filter(|n| n.ends_with("::uri")) {
        let Some(ns_end) = uri.rfind("::") else {
            continue;
        };
        let ns = &uri[..ns_end];
        let path_cmd = format!("{ns}::path");
        let query_cmd = format!("{ns}::query");
        let path = all_names.contains(&path_cmd).then_some(path_cmd);
        let query = all_names.contains(&query_cmd).then_some(query_cmd);
        if path.is_some() || query.is_some() {
            families.insert(uri.clone(), (path, query));
        }
    }
    families
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct UriGetter {
    command: String,
    normalized: bool,
    snapshot: bool,
}

impl UriGetter {
    fn spelling(&self, command: &str) -> String {
        if self.normalized {
            format!("{command} {NORMALIZED_OPTION}")
        } else {
            command.to_owned()
        }
    }

    fn siblings(&self, families: &UriFamilies) -> (Option<String>, Option<String>) {
        families.get(&self.command).map_or((None, None), |(p, q)| {
            let supported_spelling = |name: &str| self.spelling(name);
            (
                p.as_deref().map(supported_spelling),
                q.as_deref().map(supported_spelling),
            )
        })
    }

    fn sibling_name<'a>(&self, families: &'a UriFamilies, component: &str) -> Option<&'a str> {
        let (path, query) = families.get(&self.command)?;
        // registry-axis-ok: irreducible — component labels describe the inferred request target field; until never.
        match component {
            "path" => path.as_deref(),
            "query" => query.as_deref(),
            _ => None,
        }
    }

    fn with_snapshot(mut self) -> Self {
        self.snapshot = true;
        self
    }
}

// The same literal option proof applies to URI-family getters and to the
// HTTP::path input of URI::query.
fn getter_normalized<'a>(
    ctx: TraceCtx<'_>,
    command: &str,
    args: &[String],
    mut siblings: impl Iterator<Item = &'a String>,
) -> Option<bool> {
    match args {
        [] => Some(false),
        [option]
            if option == NORMALIZED_OPTION
                && supports_normalized_flag(ctx.registry, command, ctx.options.bigip_version)
                && siblings.all(|sibling| {
                    supports_normalized_flag(ctx.registry, sibling, ctx.options.bigip_version)
                }) =>
        {
            Some(true)
        }
        _ => None,
    }
}

fn uri_getter(ctx: TraceCtx<'_>, command: &str, args: &[String]) -> Option<UriGetter> {
    let command = command.strip_prefix("::").unwrap_or(command);
    let (path, query) = ctx.families.get(command)?;
    let normalized = getter_normalized(ctx, command, args, path.iter().chain(query))?;
    Some(UriGetter {
        command: command.to_owned(),
        normalized,
        snapshot: false,
    })
}

#[derive(Clone, Copy, Default)]
struct UriAnalysisOptions<'a> {
    bigip_version: Option<&'a str>,
    /// Binding evidence for a path passed to a query extractor.
    /// Legacy CFG-only callers leave this unknown.
    path_query_bindings_trusted: Option<bool>,
    snapshot: Option<&'a SnapshotContext<'a>>,
}

struct SnapshotContext<'a> {
    fu: &'a crate::compilation_unit::FunctionUnit,
    cu: &'a crate::compilation_unit::CompilationUnit,
    escaping: std::cell::OnceCell<Option<HashSet<String>>>,
}

#[derive(Clone, Copy)]
enum ExpressionExistence<'a> {
    At(ExistencePoint),
    BeforeEffects {
        before: ExistencePoint,
        untouched: ExistencePoint,
        marker: &'a SsaStatement,
    },
}

impl ExpressionExistence<'_> {
    fn point(self, symbol: Symbol) -> ExistencePoint {
        match self {
            Self::At(point) => point,
            Self::BeforeEffects { before, marker, .. } if marker.defs.contains_key(&symbol) => {
                before
            }
            Self::BeforeEffects { untouched, .. } => untouched,
        }
    }

    fn incoming_reads(
        self,
        versions: &HashMap<Symbol, Version>,
    ) -> Cow<'_, HashMap<Symbol, Version>> {
        let mut versions = Cow::Borrowed(versions);
        if let Self::BeforeEffects { marker, .. } = self {
            for symbol in marker.defs.keys() {
                let versions = versions.to_mut();
                versions.remove(symbol);
                if let Some(&incoming) = marker.uses.get(symbol) {
                    versions.insert(*symbol, incoming);
                }
            }
        }
        versions
    }
}

impl SnapshotContext<'_> {
    fn is_fresh_procedure(&self) -> bool {
        !self.fu.name.starts_with("::when::")
            && self
                .cu
                .ir_module
                .procedures
                .get(&self.fu.name)
                .is_some_and(|procedure| procedure.body_source.is_some())
    }

    fn escaping_names(&self, registry: &CommandRegistry) -> Option<&HashSet<String>> {
        self.escaping
            .get_or_init(|| {
                if self.fu.dynamic_barrier_blocks_value_motion()
                    || self.cu.ir_module.has_dynamic_variable_trace
                    || self.cu.command_mutations.assignment_may_be_traced()
                    || self.cu.command_mutations.changes_command_resolution()
                    || self
                        .fu
                        .cfg
                        .blocks
                        .values()
                        .flat_map(|block| &block.statements)
                        .any(crate::ssa::is_unseen_call_marker)
                {
                    return None;
                }
                let mut names =
                    crate::var_observability::analyse_var_observability(&self.fu.cfg, registry)
                        .escaping_var_names();
                names.extend(self.fu.cfg.alias_observed_vars.iter().cloned());
                names.extend(self.cu.ir_module.traced_variables.iter().cloned());
                Some(names)
            })
            .as_ref()
    }
}

/// Facts shared by the SSA and expression walkers for one function.
#[derive(Clone, Copy)]
struct TraceCtx<'a> {
    cfg: &'a CfgFunction,
    options: UriAnalysisOptions<'a>,
    /// Reaching versions at scalar query operands whose reads are proven.
    path_query_reads: Option<&'a HashMap<Symbol, Version>>,
    /// Base of a verbatim expression in this function's source.
    expression_base: Option<u32>,
    /// The registry each call's decomposition is resolved through.
    registry: &'a CommandRegistry,
    ssa: &'a SsaFunction,
    families: &'a UriFamilies,
    def_sites: &'a HashMap<ValueKey, (BlockId, usize)>,
    phi_index: &'a HashMap<ValueKey, Phi>,
    /// The document's own lexing configuration, resolved from the
    /// dialect profile at the entry point and used for every re-read of
    /// command-substitution text below.
    config: tcl_lexer::LexerConfig,
    /// The text of an SSA value the lattice proves constant, whatever the
    /// constant's kind: how a computed operand reads.
    constants: &'a dyn Fn(ValueKey) -> Option<String>,
}

// Tcl quoting helper

/// Strip surrounding Tcl quoting (double-quotes or braces) from a word.
///
/// `parse_command_substitution_with_config` uses naive whitespace splitting, so
/// arguments arrive with their outer quoting intact.
fn strip_tcl_quotes(arg: &str) -> &str {
    let stripped = arg.trim();
    if stripped.len() >= 2 {
        if let Some(inner) = stripped.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
            return inner;
        }
        if let Some(inner) = stripped.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
            return inner;
        }
    }
    stripped
}

// Literal / SCCP resolution

/// Return the resolved literal string, or `None` if unknown.
fn resolve_literal<S: std::hash::BuildHasher>(
    arg: &str,
    sccp_values: Option<&HashMap<ValueKey, LatticeValue, S>>,
    uses: &HashMap<Symbol, Version>,
    ssa: &SsaFunction,
    config: tcl_lexer::LexerConfig,
) -> Option<String> {
    let cleaned = strip_tcl_quotes(arg);
    if !cleaned.contains('$') && !cleaned.contains('[') {
        return Some(cleaned.to_owned());
    }
    let sccp = sccp_values?;
    if !is_pure_var_ref(cleaned, config) {
        return None;
    }
    let var_name = normalise_var_name(cleaned);
    if var_name.is_empty() {
        return None;
    }
    let sym = ssa.var_symbol(var_name)?;
    let ver = *uses.get(&sym).unwrap_or(&0);
    // Any constant the lattice proves, a computed one included, reads as
    // the text it renders as.
    match sccp.get(&(sym, ver))? {
        LatticeValue::Const(value) => crate::value_transfer::const_text(value),
        _ => None,
    }
}

// Pattern classification

/// Return `true` when `operand` is unambiguously a path pattern.
///
/// Path-like: starts with `/` and contains no `?` or `&` or `=`.
/// Also matches file extensions (e.g. `.html`, `.js`) or path
/// segments that contain no query-string characters.
pub(crate) fn is_path_like(operand: &str) -> bool {
    if operand.contains('?') || operand.contains('&') || operand.contains('=') {
        return false;
    }
    if operand.starts_with('/') {
        return true;
    }
    // Bare file extension or path-like token (no query chars).
    operand.starts_with('.') && !operand.contains('/')
}

/// Return `true` when `operand` is unambiguously a query pattern.
///
/// Query-like: contains `&` or `=` (like `key=val`), or starts with `?`.
fn is_query_like(operand: &str) -> bool {
    operand.contains('&') || operand.contains('=') || operand.starts_with('?')
}

/// Classify a glob pattern as `"path"` or `"query"` or `None`.
///
/// * `/api/*` (no `&` / `=`) → `"path"`
/// * `*&key=*` → `"query"`
///
/// A literal question mark or one admitted by a class can constrain the whole
/// request target. Classes can rule out a component recommendation when they
/// admit ambiguous punctuation.
fn classify_glob_pattern(pattern: &str) -> Option<&'static str> {
    use tcl_syntax::glob::{PatternAtom, pattern_atoms};

    let mut atoms = pattern_atoms(pattern)
        .skip_while(|atom| *atom == Some(PatternAtom::AnyRun))
        .peekable();
    let path_prefix = atoms.peek() == Some(&Some(PatternAtom::Literal('/')));
    let mut slash = false;
    let mut query_delimiter = false;
    let mut possible_query_delimiter = false;
    for atom in atoms {
        match atom? {
            PatternAtom::Literal('?') => return None,
            PatternAtom::Literal('/') => slash = true,
            PatternAtom::Literal('&' | '=') => query_delimiter = true,
            PatternAtom::Class(class) => {
                for member in class.members() {
                    if member.contains('?') {
                        return None;
                    }
                    slash |= member.contains('/');
                    possible_query_delimiter |= member.contains('&') || member.contains('=');
                }
            }
            _ => {}
        }
    }
    match (path_prefix, slash, query_delimiter) {
        (true, _, false) if !possible_query_delimiter => Some("path"),
        (_, false, true) => Some("query"),
        _ => None,
    }
}

/// Classify the explicit delimiters in a cooked iRules ARE. A pattern
/// that refers to the URI's question mark can depend on the whole URI.
fn classify_regex_pattern(pattern: &str) -> Option<&'static str> {
    use tcl_regex::LiteralRequirement::{Absent, Required};

    let version = TclVersion::V8_4;
    let facts = crate::regex_source::inspect_literal_pattern(
        pattern,
        version,
        RegexFlags::for_release(version),
    )?
    .ok()?;
    let requirement = |byte: u8| facts.literal_requirement(u32::from(byte));
    if requirement(b'?') != Absent {
        return None;
    }
    let pair = requirement(b'=');
    let separator = requirement(b'&');
    if facts.first_required_character() == Some(u32::from(b'/'))
        && pair == Absent
        && separator == Absent
    {
        Some("path")
    } else if requirement(b'/') == Absent && (pair == Required || separator == Required) {
        Some("query")
    } else {
        None
    }
}

fn classify_anchored_regex(pattern: &str, flags: RegexFlags) -> Option<&'static str> {
    use tcl_regex::LiteralRequirement::Absent;
    use tcl_regex::{Anchor, AtomKind, LinearElement, Repetition};

    let facts =
        crate::regex_source::inspect_literal_pattern(pattern, TclVersion::V8_4, flags)?.ok()?;
    let elements = facts.linear_pattern()?;
    let (anchor, terms) = elements.split_first()?;
    match anchor {
        LinearElement::Anchor(Anchor::Bos) => {}
        LinearElement::Anchor(Anchor::Bol) if !facts.has_line_anchors() => {}
        _ => return None,
    }
    let absent = |byte: u8| facts.literal_requirement(u32::from(byte)) == Absent;
    if !absent(b'?') {
        return None;
    }
    if let Some(LinearElement::Term(first)) = terms.first()
        && first.repetition.min > 0
        && first.single_character() == Some(u32::from(b'/'))
        && fixed_path_terms(terms, facts.has_line_anchors())
    {
        return Some("path");
    }
    if !absent(b'/') {
        return None;
    }
    for (index, term) in terms.iter().enumerate() {
        let LinearElement::Term(term) = term else {
            return None;
        };
        if term.repetition != Repetition::ONCE {
            return None;
        }
        if let Some(character) = term.single_character()
            && character == u32::from(b'=')
        {
            return (index > 0).then_some("query");
        }
        // Check the spelling the ARE parser decoded. With -nocase a letter
        // admits more than one character but still expresses a query key.
        let AtomKind::Literal(character) = term.kind else {
            return None;
        };
        let byte = u8::try_from(character).ok()?;
        if !(byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.' | b'~')) {
            return None;
        }
    }
    None
}

fn fixed_path_terms(terms: &[tcl_regex::LinearElement<'_>], line_anchors: bool) -> bool {
    use tcl_regex::{Anchor, AtomKind, LinearElement};

    let body = match terms {
        [body @ .., LinearElement::Anchor(anchor)]
            if *anchor == Anchor::Eos || (*anchor == Anchor::Eol && !line_anchors) =>
        {
            body
        }
        _ => terms,
    };
    body.iter().all(|element| {
        let LinearElement::Term(term) = element else {
            return false;
        };
        // A broad class or wildcard may consume the URI's query separator.
        // Only admit atoms that represent fixed path characters.
        let character = match term.kind {
            AtomKind::Literal(character) => Some(character),
            _ => term.single_character(),
        };
        character.is_some_and(|character| !(*b"?&=").map(u32::from).contains(&character))
    })
}

// Backward SSA tracing

/// Map `(var_name, version) → (block_id, statement_index)`.
fn build_def_site_map(ssa: &SsaFunction) -> HashMap<ValueKey, (BlockId, usize)> {
    let mut result: HashMap<ValueKey, (BlockId, usize)> = HashMap::new();
    for (bn, ssa_block) in &ssa.blocks {
        for (idx, s) in ssa_block.statements.iter().enumerate() {
            for (&var, &ver) in &s.defs {
                result.insert((var, ver), (*bn, idx));
            }
        }
    }
    result
}

/// Build a `(var_name, version) → Phi` lookup table.
fn build_phi_index(ssa: &SsaFunction) -> HashMap<ValueKey, Phi> {
    let mut index: HashMap<ValueKey, Phi> = HashMap::new();
    for ssa_block in ssa.blocks.values() {
        for phi in &ssa_block.phis {
            index.insert((phi.name, phi.version), phi.clone());
        }
    }
    index
}

/// Walk backward through SSA defs to find the originating `*::uri`
/// command. Returns the command name (e.g. `"HTTP::uri"`) if the value
/// provably flows from a single URI getter call with no intermediate
/// transformation, or `None` otherwise.
fn trace_to_uri_family(
    var_name: &str,
    version: Version,
    ctx: TraceCtx<'_>,
    depth: u32,
) -> Option<UriGetter> {
    if MAX_TRACE_DEPTH.exceeded(depth) {
        return None;
    }

    let sym = ctx.ssa.var_symbol(var_name)?;
    let key: ValueKey = (sym, version);
    let Some((block_id, idx)) = ctx.def_sites.get(&key).copied() else {
        // Check phi nodes via index (O(1) lookup).
        let phi = ctx.phi_index.get(&key)?;
        // All incoming edges must agree on the same origin.
        let mut origin: Option<UriGetter> = None;
        for inc_ver in phi.incoming.values() {
            if *inc_ver == 0 {
                // A version-0 incoming operand is the entry/live-in value
                // (a parameter, caller value, or uninitialised def) — NOT a
                // URI-getter result. Skipping it would attribute a merge like
                // `φ(x0_livein, x1_from_HTTP::uri)` wholly to `HTTP::uri` and
                // fire a spurious IRULE3103. The value is therefore not
                // *provably* a single URI family: bail.
                return None;
            }
            let candidate = trace_to_uri_family(var_name, *inc_ver, ctx, depth + 1)?;
            match &origin {
                None => origin = Some(candidate),
                Some(existing) if existing != &candidate => return None,
                _ => {}
            }
        }
        return origin;
    };

    let block = ctx.cfg.blocks.get(&block_id)?;
    let ssa_block = ctx.ssa.blocks.get(&block_id)?;
    if idx >= block.statements.len() {
        return None;
    }
    let stmt = &block.statements[idx];
    let ssa_stmt = &ssa_block.statements[idx];

    match stmt {
        Statement::Call {
            command,
            args,
            defs,
            ..
        } if !defs.is_empty() => uri_getter(ctx, command, args),
        Statement::AssignValue { value, .. } => {
            let value = value.trim();
            if let Some((cmd_name, cmd_args)) =
                parse_command_substitution_with_config(value, ctx.config)
            {
                return uri_getter(ctx, &cmd_name, &cmd_args);
            }
            if is_pure_var_ref(value, ctx.config) {
                let src_name = normalise_var_name(value);
                if !src_name.is_empty() {
                    let src_ver = ctx
                        .ssa
                        .var_symbol(src_name)
                        .and_then(|s| ssa_stmt.uses.get(&s))
                        .copied()
                        .unwrap_or(0);
                    if src_ver > 0 {
                        return trace_to_uri_family(src_name, src_ver, ctx, depth + 1);
                    }
                }
            }
            None
        }
        _ => None,
    }
}

/// Return the `*::uri` command name if `input_arg` traces back to one.
fn arg_traces_to_uri_family(
    input_arg: &str,
    ssa_stmt: &SsaStatement,
    ctx: TraceCtx<'_>,
) -> Option<UriGetter> {
    if is_pure_var_ref(input_arg, ctx.config) {
        let var_name = normalise_var_name(input_arg);
        if var_name.is_empty() {
            return None;
        }
        let ver = ctx
            .ssa
            .var_symbol(var_name)
            .and_then(|s| ssa_stmt.uses.get(&s))
            .copied()
            .unwrap_or(0);
        if ver == 0 {
            return None;
        }
        return trace_to_uri_family(var_name, ver, ctx, 0).map(UriGetter::with_snapshot);
    }

    if input_arg.starts_with('[')
        && input_arg.ends_with(']')
        && let Some((cmd, args)) = parse_command_substitution_with_config(input_arg, ctx.config)
    {
        return uri_getter(ctx, &cmd, &args);
    }
    None
}

// Message builders

fn split_message(families: &UriFamilies, getter: &UriGetter, sep: &str) -> String {
    let (path_cmd, query_cmd) = getter.siblings(families);
    let uri_cmd = getter.spelling(&getter.command);
    let has_q = sep.contains('?');
    let has_amp = sep.contains('&');
    let query_presence_note = if has_q && let Some(query) = query_cmd.as_deref() {
        let value = if getter.snapshot { "saved URI" } else { "URI" };
        format!(
            " Keep the {value} when distinguishing an absent query from an explicit empty query. An empty value from {query} can represent either case."
        )
    } else {
        String::new()
    };

    if getter.snapshot {
        let accessors = if has_amp && !has_q {
            query_cmd
                .as_deref()
                .into_iter()
                .collect::<Vec<_>>()
                .join(" and ")
        } else {
            [path_cmd.as_deref(), query_cmd.as_deref()]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" and ")
        };
        if !accessors.is_empty() {
            let mut message = snapshot_message(&uri_cmd, "split", &accessors);
            message.push_str(&query_presence_note);
            return message;
        }
    }

    let join_path_query = || {
        let mut parts = Vec::new();
        if let Some(p) = path_cmd.as_deref() {
            parts.push(p);
        }
        if let Some(q) = query_cmd.as_deref() {
            parts.push(q);
        }
        parts.join(" and ")
    };

    if has_q && !has_amp {
        return format!(
            "Splitting {uri_cmd} on '?' to extract path or query; \
             use {} instead for clearer, more efficient URI decomposition.{query_presence_note}",
            join_path_query()
        );
    }
    if has_amp && !has_q {
        if let Some(q) = query_cmd {
            return format!(
                "Splitting {uri_cmd} on '&' to parse query parameters; \
                 use {q} to obtain the query string directly, then split on '&' if needed.",
            );
        }
        return format!(
            "Splitting {uri_cmd} on '&' to parse query parameters; \
             consider using the query-string accessor directly.",
        );
    }
    format!(
        "Splitting {uri_cmd} on '?' and '&' to decompose the request; \
         use {} for clearer, more efficient URI handling.{query_presence_note}",
        join_path_query()
    )
}

fn comparison_message(
    families: &UriFamilies,
    getter: &UriGetter,
    op_name: &str,
    component: &str,
) -> String {
    let uri_cmd = getter.spelling(&getter.command);
    if getter.snapshot
        && let Some(accessor) = getter.sibling_name(families, component)
    {
        return snapshot_message(&uri_cmd, op_name, &getter.spelling(accessor));
    }
    let (path_cmd, query_cmd) = getter.siblings(families);
    if component == "path"
        && let Some(p) = path_cmd
    {
        return format!(
            "{uri_cmd} used with {op_name} on a path-like pattern; \
                 use {p} instead for clearer intent and to avoid query-string interference.",
        );
    }
    if component == "query"
        && let Some(q) = query_cmd
    {
        return format!(
            "{uri_cmd} used with {op_name} on a query-like pattern; \
                 use {q} instead for direct access to the query string.",
        );
    }
    let mut parts = Vec::new();
    if let Some(p) = path_cmd {
        parts.push(p);
    }
    if let Some(q) = query_cmd {
        parts.push(q);
    }
    format!(
        "{uri_cmd} used with {op_name}; consider using {} for more precise matching.",
        parts.join(" or ")
    )
}

fn string_first_message(families: &UriFamilies, getter: &UriGetter, needle: &str) -> String {
    let (path_cmd, query_cmd) = getter.siblings(families);
    let uri_cmd = getter.spelling(&getter.command);
    let mut parts = Vec::new();
    if let Some(p) = path_cmd {
        parts.push(p);
    }
    if let Some(q) = query_cmd {
        parts.push(q);
    }
    let accessors = parts.join(" and ");
    let use_components = if getter.snapshot {
        format!("capture {accessors} alongside the original getter")
    } else {
        format!("use {accessors} to read the components directly")
    };
    let mut message =
        format!("If this search for '{needle}' in {uri_cmd} decomposes the URI, {use_components}.");
    if needle == "?" {
        message.push_str(" Keep the full URI when checking for an explicit empty query.");
    }
    message
}

fn snapshot_message(uri_cmd: &str, op_name: &str, accessors: &str) -> String {
    format!(
        "{op_name} uses a saved {uri_cmd} value. Capture {accessors} alongside the original getter and use the saved component here."
    )
}

fn expr_hit_message(
    families: &UriFamilies,
    getter: &UriGetter,
    op_name: &str,
    component: &str,
) -> String {
    // value-transfer-ok: irreducible — choose the message for the URI extractor and getter already resolved by the analysis.
    // registry-axis-ok: irreducible — this message names the two operands resolved by the component proof; until never.
    if op_name == "URI::query" && getter.command == "HTTP::path" {
        let uri = getter.spelling("HTTP::uri");
        let query = getter.spelling("HTTP::query");
        if getter.snapshot {
            let accessor = if component == "parameter" {
                &uri
            } else {
                &query
            };
            return format!(
                "The saved HTTP::path excludes the original request query. Capture [{accessor}] alongside the original getter whenever you save the path, and use the saved {} here.",
                if component == "parameter" {
                    "URI for named parameter lookup"
                } else {
                    "query"
                }
            );
        }
        return if component == "parameter" {
            format!(
                "HTTP::path excludes the request query. Pass [{uri}] to URI::query for named parameter lookup."
            )
        } else {
            format!("HTTP::path excludes the request query. Use [{query}] to read the full query.")
        };
    }
    // registry-axis-ok: irreducible — whole-query extraction has accessor-specific wording; until never.
    if op_name == "URI::query"
        && let Some(query) = getter.siblings(families).1
    {
        let uri_cmd = getter.spelling(&getter.command);
        return if getter.snapshot {
            snapshot_message(&uri_cmd, op_name, &query)
        } else {
            format!(
                "URI::query extracts the whole query from {uri_cmd}; use {query} to read that component directly."
            )
        };
    }
    if op_name == "string first" {
        return string_first_message(families, getter, component);
    }
    if op_name == "split" {
        return split_message(families, getter, component);
    }
    comparison_message(families, getter, op_name, component)
}

// Expression-level detection

/// Default classification for operators that pick `"path"` first
/// (literal `/`-prefix or `.ext`) and otherwise `"query"`.
fn classify_path_first(operand: &str) -> Option<&'static str> {
    if is_path_like(operand) {
        Some("path")
    } else if is_query_like(operand) {
        Some("query")
    } else {
        None
    }
}

/// Return `"path"` or `"query"` for a literal operand, or `None`.
fn classify_operand_for_op(op: BinOp, operand: &str) -> Option<&'static str> {
    match op {
        BinOp::StartsWith | BinOp::Contains | BinOp::StrEq | BinOp::StrEquals | BinOp::Eq => {
            classify_path_first(operand)
        }
        BinOp::EndsWith => {
            // `ends_with` widens "no query chars" to "path" (a bare suffix
            // like ".html" without a leading `/` is still path-shaped),
            // but query indicators still win.
            if is_query_like(operand) {
                Some("query")
            } else if !operand.contains('?') && !operand.contains('&') && !operand.contains('=') {
                Some("path")
            } else {
                None
            }
        }
        BinOp::Matches | BinOp::MatchesGlob => classify_glob_pattern(operand),
        BinOp::MatchesRegex => classify_regex_pattern(operand),
        _ => None,
    }
}

fn is_comparison_op(op: BinOp) -> bool {
    matches!(
        op,
        BinOp::StartsWith
            | BinOp::EndsWith
            | BinOp::Contains
            | BinOp::Matches
            | BinOp::MatchesGlob
            | BinOp::MatchesRegex
            | BinOp::StrEq
            | BinOp::StrEquals
            | BinOp::Eq
    )
}

/// Return the unquoted literal text from an expression node, or `None`.
fn expr_literal_text(
    node: &ExprNode,
    ssa_versions: &HashMap<Symbol, Version>,
    ctx: TraceCtx<'_>,
) -> Option<String> {
    match node {
        // `$` and `[` substitute, so `"/api$x"` is not the text `/api$x`.
        ExprNode::String { text, .. } => match tcl_syntax::expr::quoted_string_body(text) {
            Some(body) => (!body.contains(['$', '['])).then(|| body.to_owned()),
            None => tcl_syntax::word_rules::whole_braced_word(text).map(str::to_owned),
        },
        ExprNode::Literal { text, .. } => Some(text.clone()),
        // A variable the lattice proves constant at the condition.
        ExprNode::Var { name, .. } => {
            let symbol = ctx.ssa.var_symbol(normalise_var_name(name))?;
            (ctx.constants)((symbol, *ssa_versions.get(&symbol)?))
        }
        _ => None,
    }
}

/// Cook a literal as the pattern operator receives it, before its own
/// glob or regular expression escape processing.
fn cooked_pattern_operand(
    node: &ExprNode,
    ssa_versions: &HashMap<Symbol, Version>,
    ctx: TraceCtx<'_>,
) -> Option<String> {
    if let ExprNode::String { text, .. } = node {
        let quoted = tcl_syntax::expr::quoted_string_body(text);
        let body = quoted.or_else(|| tcl_syntax::word_rules::whole_braced_word(text))?;
        return crate::value_transfer::recorded_word_value(body, quoted.is_none(), &ctx.config)
            .map(std::borrow::Cow::into_owned);
    }
    expr_literal_text(node, ssa_versions, ctx)
}

/// Return the `*::uri` command name if `node` traces back to one.
fn expr_traces_to_uri(
    node: &ExprNode,
    ssa_versions: &HashMap<Symbol, Version>,
    ctx: TraceCtx<'_>,
) -> Option<UriGetter> {
    match node {
        ExprNode::Command { text, .. } => {
            let (cmd, args) = parse_command_substitution_with_config(text, ctx.config)?;
            uri_getter(ctx, &cmd, &args)
        }
        ExprNode::Var { name, .. } => {
            let ver = ctx
                .ssa
                .var_symbol(name)
                .and_then(|s| ssa_versions.get(&s))
                .copied()
                .unwrap_or(0);
            if ver == 0 {
                return None;
            }
            trace_to_uri_family(name, ver, ctx, 0).map(UriGetter::with_snapshot)
        }
        _ => None,
    }
}

/// A hit produced by the expression walker: `(uri_cmd, op_name, component)`.
type ExprHit = (UriGetter, String, String);

enum ExprFinding {
    Other(ExprHit, Option<Span>),
    InlinePathQuery(ExprHit, Span),
}

#[derive(Default)]
struct OrderedQueryFindings {
    saved: Vec<(ExprHit, Span)>,
    reachable_inline: Option<HashSet<Span>>,
    saw_unbound: bool,
}

fn expr_operand_span(text: &str, offset: u32, ctx: TraceCtx<'_>) -> Option<Span> {
    checked_source_span(text, ctx.expression_base?.checked_add(offset)?, ctx)
}

fn checked_source_span(text: &str, start: u32, ctx: TraceCtx<'_>) -> Option<Span> {
    let snapshot = ctx.options.snapshot?;
    let end = start.checked_add(u32::try_from(text.len()).ok()?)?;
    let span = Span::new(start, end);
    let written = snapshot
        .cu
        .source
        .get(snapshot.fu.abs_span(span).as_range())?;
    (written == text).then_some(span)
}

fn expr_subject_span(node: &ExprNode, ctx: TraceCtx<'_>) -> Option<Span> {
    match node {
        ExprNode::Command { text, start, .. } | ExprNode::Var { text, start, .. } => {
            expr_operand_span(text, *start, ctx)
        }
        _ => None,
    }
}

fn expr_warning(
    (getter, command, component): ExprHit,
    span: Span,
    ctx: TraceCtx<'_>,
) -> TaintWarning {
    TaintWarning {
        span,
        variable: String::new(),
        message: expr_hit_message(ctx.families, &getter, &command, &component),
        sink_command: command,
        code: DiagCode::Irule3103,
        replacement: None,
        fixes: Vec::new(),
    }
}

fn check_expr_binary(
    op: BinOp,
    left: &ExprNode,
    right: &ExprNode,
    ssa_versions: &HashMap<Symbol, Version>,
    ctx: TraceCtx<'_>,
) -> Option<ExprFinding> {
    if !is_comparison_op(op) {
        return None;
    }

    // Pattern: <uri_expr> op <literal>
    if let Some(uri_cmd) = expr_traces_to_uri(left, ssa_versions, ctx)
        && let Some(lit) = if matches!(
            op,
            BinOp::Matches | BinOp::MatchesGlob | BinOp::MatchesRegex
        ) {
            cooked_pattern_operand(right, ssa_versions, ctx)
        } else {
            expr_literal_text(right, ssa_versions, ctx)
        }
        && let Some(component) = classify_operand_for_op(op, &lit)
    {
        return Some(ExprFinding::Other(
            (uri_cmd, op.as_str().to_owned(), component.to_owned()),
            expr_subject_span(left, ctx),
        ));
    }

    // Reversed operand order (uncommon but possible with eq/equals/==).
    if matches!(op, BinOp::StrEq | BinOp::StrEquals | BinOp::Eq)
        && let Some(uri_cmd) = expr_traces_to_uri(right, ssa_versions, ctx)
        && let Some(lit) = expr_literal_text(left, ssa_versions, ctx)
        && let Some(component) = classify_operand_for_op(op, &lit)
    {
        return Some(ExprFinding::Other(
            (uri_cmd, op.as_str().to_owned(), component.to_owned()),
            expr_subject_span(right, ctx),
        ));
    }
    None
}

/// Trace a single `[…] $var` argument through SSA to its `*::uri`
/// origin, given the live versions at the use site. Used by both
/// `check_expr_command`'s `string match` / `string first` / `split`
/// branches.
fn input_arg_uri(
    input_arg: &str,
    ssa_versions: &HashMap<Symbol, Version>,
    ctx: TraceCtx<'_>,
) -> Option<UriGetter> {
    let var_name = normalise_var_name(input_arg);
    if !is_pure_var_ref(input_arg, ctx.config) || var_name.is_empty() {
        return None;
    }
    let ver = ctx
        .ssa
        .var_symbol(var_name)
        .and_then(|s| ssa_versions.get(&s))
        .copied()
        .unwrap_or(0);
    if ver == 0 {
        return None;
    }
    trace_to_uri_family(var_name, ver, ctx, 0).map(UriGetter::with_snapshot)
}

fn check_expr_command(
    text: &str,
    start: u32,
    ssa_versions: &HashMap<Symbol, Version>,
    ctx: TraceCtx<'_>,
    out: &mut Vec<ExprFinding>,
) -> Option<ExprFinding> {
    let (cmd_name, arguments) = parse_command_substitution_with_spans_and_config(text, ctx.config)?;
    let source = expr_operand_span(text, start, ctx);
    let component = component_command(ctx.registry, &cmd_name).is_some();
    let nested_ctx = source.and_then(|_| nested_path_query_context(ctx));
    if (component || nested_ctx.is_some())
        && let Some(tokens) = substitution_tokens(text, source.map_or(0, Span::start), ctx)
    {
        if let Some(nested_ctx) = nested_ctx {
            let direct = inline_path_query(tokens.words(), nested_ctx);
            let mut hits = Vec::new();
            if direct.is_none() {
                nested_direct_path_queries(tokens.words(), nested_ctx, &mut hits, 0);
            }
            if (direct.is_some() || !hits.is_empty())
                && tcl_lexer::first_parse_cut(text, ctx.config).is_none()
            {
                if let Some((hit, span)) = direct {
                    return Some(ExprFinding::InlinePathQuery(hit, span));
                }
                out.extend(
                    hits.into_iter()
                        .map(|(hit, span)| ExprFinding::InlinePathQuery(hit, span)),
                );
            }
        }
        if component
            && let Some((hit, span)) = check_component_call(tokens.words(), None, ssa_versions, ctx)
        {
            return Some(ExprFinding::Other(hit, source.map(|_| span)));
        }
    }

    let (cmd_args, spans): (Vec<_>, Vec<_>) = arguments.into_iter().unzip();
    let (hit, subject) = match decomposition(ctx.registry, &cmd_name, &cmd_args)? {
        Decomposition::Match => {
            let mut remaining: &[String] = &cmd_args[1..];
            if remaining.first().is_some_and(|w| w == "-nocase") {
                remaining = &remaining[1..];
            }
            if remaining.len() < 2 {
                return None;
            }
            let pattern_index = cmd_args.len() - remaining.len();
            let tokens = substitution_tokens(text, source.map_or(0, Span::start), ctx)?;
            let pattern_word = tokens.words().get(pattern_index + 1)?;
            if matches!(pattern_word, WordExpr::Variable { .. }) {
                return None;
            }
            let pattern = command_operand_value(pattern_word, ssa_versions, ctx)?;
            let input_arg = strip_tcl_quotes(&remaining[1]).to_owned();
            let uri_cmd = input_arg_uri(&input_arg, ssa_versions, ctx)?;
            let component = classify_glob_pattern(&pattern)?;
            let subject = cmd_args.len() - remaining.len() + 1;
            Some((
                (uri_cmd, "string match".to_owned(), component.to_owned()),
                subject,
            ))
        }
        Decomposition::First if cmd_args.len() >= 3 => {
            let needle = strip_tcl_quotes(&cmd_args[1]).to_owned();
            let input_arg = strip_tcl_quotes(&cmd_args[2]).to_owned();
            let uri_cmd = input_arg_uri(&input_arg, ssa_versions, ctx)?;
            needle
                .chars()
                .any(|c| QUERY_CHARS.contains(&c))
                .then(|| ((uri_cmd, "string first".to_owned(), needle), 2))
        }
        Decomposition::Split if cmd_args.len() >= 2 => {
            let sep = strip_tcl_quotes(&cmd_args[1]).to_owned();
            if !sep.chars().any(|c| QUERY_CHARS.contains(&c)) {
                return None;
            }
            let input_arg = strip_tcl_quotes(&cmd_args[0]).to_owned();
            let uri_cmd = input_arg_uri(&input_arg, ssa_versions, ctx)?;
            Some(((uri_cmd, "split".to_owned(), sep), 0))
        }
        Decomposition::First | Decomposition::Split => None,
    }?;
    let span = source.and_then(|command| {
        let subject = spans.get(subject)?;
        Some(Span::new(
            command.start().checked_add(subject.start())?,
            command.start().checked_add(subject.end())?,
        ))
    });
    Some(ExprFinding::Other(hit, span))
}

/// The URI retains an explicit empty query separator even when the query
/// getter returns the same empty value as an absent query. A presence test
/// on the position of that separator is independent of URI decomposition.
fn query_separator_presence_test(
    op: BinOp,
    left: &ExprNode,
    right: &ExprNode,
    ctx: TraceCtx<'_>,
) -> bool {
    let (text, bound, op) = match (left, right) {
        (ExprNode::Command { text, .. }, _) => (text, right, op),
        (_, ExprNode::Command { text, .. }) => (
            text,
            left,
            match op {
                BinOp::Lt => BinOp::Gt,
                BinOp::Le => BinOp::Ge,
                BinOp::Gt => BinOp::Lt,
                BinOp::Ge => BinOp::Le,
                other => other,
            },
        ),
        _ => return false,
    };
    let checks_presence = match bound {
        ExprNode::Literal { text, .. } => text == "0" && matches!(op, BinOp::Lt | BinOp::Ge),
        ExprNode::Unary {
            op: UnaryOp::Neg,
            operand,
        } => {
            matches!(operand.as_ref(), ExprNode::Literal { text, .. } if text == "1")
                && matches!(op, BinOp::Eq | BinOp::Ne | BinOp::Le | BinOp::Gt)
        }
        _ => false,
    };
    if !checks_presence {
        return false;
    }
    let Some((command, args)) = parse_command_substitution_with_config(text, ctx.config) else {
        return false;
    };
    matches!(args.as_slice(), [_, separator, _] if strip_tcl_quotes(separator) == "?")
        && decomposition(ctx.registry, &command, &args) == Some(Decomposition::First)
}

fn component_command(
    registry: &CommandRegistry,
    command: &str,
) -> Option<(NativeEvalId, &'static str)> {
    let spec = registry.get(command)?;
    let SemanticsDeclaration::Declared(semantics) = spec.semantics else {
        return None;
    };
    match semantics.route() {
        EvalRoute::Direct {
            id: id @ (NativeEvalId::UriQuery | NativeEvalId::RegexpMatch),
        } => Some((id, spec.name)),
        _ => None,
    }
}

fn substitution_tokens(text: &str, start: u32, ctx: TraceCtx<'_>) -> Option<CommandTokens> {
    let body = text.strip_prefix('[')?.strip_suffix(']')?;
    single_command_tokens(body, start.checked_add(1)?, ctx)
}

fn single_command_tokens(body: &str, base: u32, ctx: TraceCtx<'_>) -> Option<CommandTokens> {
    let commands = segment_commands_with_offset_and_config(body, base, ctx.config);
    let [command] = commands.as_slice() else {
        return None;
    };
    if command.is_partial {
        return None;
    }
    let source = SourceMap::new(body).with_base(base, 0, 0);
    Some(CommandTokens::from_segmented(&source, ctx.config, command))
}

fn checked_substitution_tokens(text: &str, start: u32, ctx: TraceCtx<'_>) -> Option<CommandTokens> {
    checked_source_span(text, start, ctx)?;
    substitution_tokens(text, start, ctx)
}

fn inline_path_query(words: &[WordExpr], ctx: TraceCtx<'_>) -> Option<(ExprHit, Span)> {
    let [WordExpr::Literal { text, .. }, args @ ..] = words else {
        return None;
    };
    let (NativeEvalId::UriQuery, command) = component_command(ctx.registry, text)? else {
        return None;
    };
    let [
        WordExpr::CommandSubstitution { spelling, .. },
        parameters @ ..,
    ] = args
    else {
        return None;
    };
    let component = match parameters {
        [] => "query",
        [WordExpr::Literal { .. } | WordExpr::BracedLiteral { .. }] => "parameter",
        _ => return None,
    };
    let (getter, span) = path_query_subject(args, ctx)?;
    (checked_source_span(spelling, span.start(), ctx)? == span)
        .then(|| ((getter, command.to_owned(), component.to_owned()), span))
}

fn nested_path_query_context(ctx: TraceCtx<'_>) -> Option<TraceCtx<'_>> {
    // No statement-level reaching version proves a saved value at a nested
    // command read, since earlier words may write to it.
    (ctx.options.path_query_bindings_trusted == Some(true)).then_some(TraceCtx {
        path_query_reads: None,
        ..ctx
    })
}

/// Visit written command substitutions in arguments. The caller handles the
/// root command, and braced words are passed as data by Tcl.
fn nested_direct_path_queries(
    words: &[WordExpr],
    ctx: TraceCtx<'_>,
    out: &mut Vec<(ExprHit, Span)>,
    depth: u32,
) {
    if depth >= MAX_NESTED_PATH_QUERY_DEPTH {
        return;
    }
    let [WordExpr::Literal { .. }, args @ ..] = words else {
        return;
    };
    if args.iter().any(|arg| {
        matches!(
            arg,
            WordExpr::Expand { .. }
                | WordExpr::Opaque { .. }
                | WordExpr::Template {
                    rejected: Some(_),
                    ..
                }
        )
    }) {
        return;
    }
    for arg in args {
        let WordExpr::CommandSubstitution { spelling, source } = arg else {
            continue;
        };
        let Some(child) = checked_substitution_tokens(spelling, source.span.start(), ctx) else {
            continue;
        };
        if let Some(hit) = inline_path_query(child.words(), ctx) {
            out.push(hit);
        }
        nested_direct_path_queries(child.words(), ctx, out, depth + 1);
    }
}

fn command_operand_value(
    word: &WordExpr,
    versions: &HashMap<Symbol, Version>,
    ctx: TraceCtx<'_>,
) -> Option<String> {
    let (text, braced) = match word {
        WordExpr::Literal { text, .. } => (text, false),
        WordExpr::BracedLiteral { text, .. } => (text, true),
        WordExpr::Template {
            parts,
            rejected: None,
            ..
        } => {
            let [WordPart::Text { text, .. }] = parts.as_slice() else {
                return None;
            };
            (text, false)
        }
        WordExpr::Variable { spelling, .. } if is_pure_var_ref(spelling, ctx.config) => {
            let sym = ctx.ssa.var_symbol(normalise_var_name(spelling))?;
            return (ctx.constants)((sym, *versions.get(&sym)?));
        }
        _ => return None,
    };
    if braced {
        crate::value_transfer::recorded_word_value(text, true, &ctx.config)
            .map(std::borrow::Cow::into_owned)
    } else {
        // WordExpr already distinguished literal text parts from substitutions.
        Some(tcl_lexer::backslash_subst_in(text, ctx.config.escapes).into_owned())
    }
}

fn positional_regex(
    resolved: &ResolvedInvocation<'_, '_>,
    args: &[Option<String>],
) -> Option<(usize, &'static str)> {
    let effects = resolved.option_effects();
    if !effects.complete
        || effects.reserved_trailing_words() == Some(1)
        || effects.suppresses(ArgRole::VarWrite)
    {
        return None;
    }
    let pattern = resolved
        .pattern_args()
        .into_iter()
        .find(|operand| operand.kind == PatternType::Regex)?;
    let index = usize::from(pattern.index);
    let [Some(pattern), _] = args.get(index..)? else {
        return None;
    };
    // A value-taking option can change the subject offset. This prefix proof
    // is only for a search starting at the beginning of the subject.
    let options = resolved.semantics.options;
    if args[..index].iter().any(|argument| {
        !argument.as_deref().is_some_and(|name| {
            options
                .base
                .iter()
                .chain(options.form)
                .any(|option| option.name == name && matches!(option.value, OptionValue::Flag))
        })
    }) {
        return None;
    }
    let component = classify_anchored_regex(pattern, effects.regex_flags(TclVersion::V8_4))?;
    Some((index + 1, component))
}

fn path_query_getter(ctx: TraceCtx<'_>, command: &str, args: &[String]) -> Option<UriGetter> {
    if ctx.options.path_query_bindings_trusted == Some(false) {
        return None;
    }
    let (uri, (Some(path), query)) = ctx.families.get_key_value("HTTP::uri")? else {
        return None;
    };
    if command.trim_start_matches("::") != path {
        return None;
    }
    let normalized = getter_normalized(ctx, path, args, std::iter::once(uri).chain(query.iter()))?;
    if normalized && ctx.options.path_query_bindings_trusted != Some(true) {
        return None;
    }
    Some(UriGetter {
        command: path.clone(),
        normalized,
        snapshot: false,
    })
}

fn scalar_query_subject(args: &[WordExpr], config: tcl_lexer::LexerConfig) -> Option<(&str, Span)> {
    let [WordExpr::Variable { spelling, source }, rest @ ..] = args else {
        return None;
    };
    if rest.len() > 1
        || rest
            .iter()
            .any(|w| !matches!(w, WordExpr::Literal { .. } | WordExpr::BracedLiteral { .. }))
    {
        return None;
    }
    let name = crate::value_provenance::pure_copy_source(spelling, config)?;
    (!name.contains(':')).then_some((name, source.span))
}

// A saved path carries the request state at the proven scalar assignment.
fn saved_path_read(name: &str, span: Span, ctx: TraceCtx<'_>) -> Option<(UriGetter, Span)> {
    let reads = ctx.path_query_reads?;
    if ctx.options.path_query_bindings_trusted != Some(true) {
        return None;
    }
    let symbol = ctx.ssa.var_symbol(name)?;
    let version = *reads.get(&symbol)?;
    if version == 0 {
        return None;
    }
    let mut remaining = MAX_PATH_SNAPSHOT_TRACE_STEPS;
    let path = trace_saved_path((symbol, version), ctx, 0, &mut remaining)?.with_snapshot();
    Some((path, complete_source_word(span, ctx)?))
}

fn complete_source_word(span: Span, ctx: TraceCtx<'_>) -> Option<Span> {
    let snapshot = ctx.options.snapshot?;
    let abs = snapshot.fu.abs_span(span);
    let written = tcl_lexer::word_span_at(&snapshot.cu.source, abs);
    let end = span
        .end()
        .checked_add(written.end().checked_sub(abs.end())?)?;
    Some(Span::new(span.start(), end))
}

// Only scalar assignments and agreeing phi inputs preserve this provenance.
// A shared budget bounds wide diamonds as well as deeply recursive graphs.
fn trace_saved_path(
    key: ValueKey,
    ctx: TraceCtx<'_>,
    depth: u32,
    remaining: &mut usize,
) -> Option<UriGetter> {
    if MAX_TRACE_DEPTH.exceeded(depth) || *remaining == 0 || key.1 == 0 {
        return None;
    }
    *remaining -= 1;
    let snapshot = ctx.options.snapshot?;
    let name = ctx.ssa.var_name(key.0);
    if name.contains([':', '(']) {
        return None;
    }
    let result = trace_saved_path_shape(key, ctx, depth, remaining)?;
    (!snapshot.escaping_names(ctx.registry)?.contains(name)).then_some(result)
}

fn trace_saved_path_shape(
    key: ValueKey,
    ctx: TraceCtx<'_>,
    depth: u32,
    remaining: &mut usize,
) -> Option<UriGetter> {
    let snapshot = ctx.options.snapshot?;
    let name = ctx.ssa.var_name(key.0);
    let Some(&(block, index)) = ctx.def_sites.get(&key) else {
        let phi = ctx.phi_index.get(&key)?;
        let mut origin = None;
        for version in phi.incoming.values() {
            let candidate = trace_saved_path((key.0, *version), ctx, depth + 1, remaining)?;
            if origin.as_ref().is_some_and(|old| old != &candidate) {
                return None;
            }
            origin = Some(candidate);
        }
        return origin;
    };
    let def = ctx.ssa.blocks.get(&block)?.statements.get(index)?;
    if !def.may_defs.is_empty() || def.defs.len() != 1 || def.defs.get(&key.0) != Some(&key.1) {
        return None;
    }
    let Statement::AssignValue {
        name: assigned,
        tokens: Some(tokens),
        ..
    } = &def.statement
    else {
        return None;
    };
    if assigned.as_str() != name {
        return None;
    }
    let setter = scalar_assignment_head(tokens, name, ctx.registry)?;
    if !snapshot.cu.command_mutations.trusts(setter)
        || !snapshot.cu.command_mutations.trusts_proc_binding(setter)
        || snapshot.cu.procedures.keys().any(|name| {
            name.strip_suffix(setter.trim_start_matches("::"))
                .is_some_and(|prefix| prefix.ends_with("::"))
        })
    {
        return None;
    }
    match &tokens.words()[2] {
        WordExpr::CommandSubstitution { spelling, .. } if def.uses.is_empty() => {
            let (command, args) = parse_command_substitution_with_config(spelling, ctx.config)?;
            path_query_getter(ctx, &command, &args)
        }
        WordExpr::Variable { spelling, .. } => {
            let source = crate::value_provenance::pure_copy_source(spelling, ctx.config)?;
            let symbol = ctx.ssa.var_symbol(source)?;
            if def.uses.len() != 1
                || def.quoted_uses.contains(&symbol)
                || def.name_only_uses.contains(&symbol)
            {
                return None;
            }
            let version = *def.uses.get(&symbol)?;
            trace_saved_path((symbol, version), ctx, depth + 1, remaining)
        }
        _ => None,
    }
}

fn scalar_assignment_head<'a>(
    tokens: &'a CommandTokens,
    name: &str,
    registry: &CommandRegistry,
) -> Option<&'a str> {
    let [
        WordExpr::Literal { text: head, .. },
        WordExpr::Literal { text: output, .. },
        _,
    ] = tokens.words()
    else {
        return None;
    };
    (registry.get(head)?.lowering_hook == Some(LoweringHookId::Set)
        && output == name
        && !name.contains(['(', ':']))
    .then_some(head.as_str())
}

fn path_query_subject(args: &[WordExpr], ctx: TraceCtx<'_>) -> Option<(UriGetter, Span)> {
    match args.first()? {
        WordExpr::Variable { .. } => {
            let (name, span) = scalar_query_subject(args, ctx.config)?;
            saved_path_read(name, span, ctx)
        }
        WordExpr::CommandSubstitution { spelling, source } => {
            let (command, arguments) =
                parse_command_substitution_with_config(spelling, ctx.config)?;
            let path = path_query_getter(ctx, &command, &arguments)?;
            let span = source.span;
            let written = tcl_lexer::word_span_at(spelling, Span::new(0, span.len()));
            let end = span.start().saturating_add(written.end());
            Some((path, Span::new(span.start(), end)))
        }
        _ => None,
    }
}

fn check_component_call(
    words: &[WordExpr],
    canonical: Option<&str>,
    versions: &HashMap<Symbol, Version>,
    ctx: TraceCtx<'_>,
) -> Option<(ExprHit, Span)> {
    let (head, args) = words.split_first()?;
    let WordExpr::Literal { text, .. } = head else {
        return None;
    };
    let command = canonical.unwrap_or(text);
    component_command(ctx.registry, command)?;
    let values: Vec<_> = args
        .iter()
        .map(|word| command_operand_value(word, versions, ctx))
        .collect();
    let arguments: Vec<_> = args
        .iter()
        .zip(&values)
        .map(|(word, value)| {
            if matches!(word, WordExpr::Expand { .. }) {
                InvocationWord::Expanded
            } else {
                value
                    .as_deref()
                    .map_or(InvocationWord::Dynamic, InvocationWord::Literal)
            }
        })
        .collect();
    let resolved = ctx
        .registry
        .resolve_structured_invocation(
            InvocationWords::structured(InvocationWord::Literal(command), &arguments),
            ctx.registry.own_surface_query(),
        )
        .resolved()?;
    let Some(EvalRoute::Direct { id }) = resolved.semantics.value.route() else {
        return None;
    };
    let (index, component) = match id {
        // value-transfer-ok: dataflow — locate the extracted URI operand through the resolved evaluation route.
        NativeEvalId::UriQuery => match args {
            [_] => (0, "query"),
            [_, _] => (0, "parameter"),
            _ => return None,
        },
        // value-transfer-ok: dataflow — read the pattern and subject roles of the resolved regex route.
        NativeEvalId::RegexpMatch => positional_regex(&resolved, &values)?,
        _ => return None,
    };
    let input = args.get(index)?;
    if id == NativeEvalId::UriQuery
        && let Some((path, span)) = path_query_subject(args, ctx)
    {
        return Some((
            (
                path,
                resolved.canonical_command.to_owned(),
                component.to_owned(),
            ),
            span,
        ));
    }
    let getter = match input {
        WordExpr::Variable { spelling, .. } => input_arg_uri(spelling, versions, ctx),
        WordExpr::CommandSubstitution { spelling, .. } => {
            let (command, args) = parse_command_substitution_with_config(spelling, ctx.config)?;
            uri_getter(ctx, &command, &args)
        }
        _ => None,
    }?;
    if component == "parameter" {
        return None;
    }
    let spec = ctx.registry.get(&getter.command)?;
    if !spec
        .side_effects
        .iter()
        .any(|effect| effect.target == SideEffectTarget::HttpUri)
    {
        return None;
    }
    getter.sibling_name(ctx.families, component)?;
    let hit = (
        getter,
        resolved.canonical_command.to_owned(),
        component.to_owned(),
    );
    let span = if id == NativeEvalId::UriQuery {
        head.source().span
    } else {
        let span = input.source().span;
        if ctx.expression_base.is_some() {
            complete_source_word(span, ctx).unwrap_or(span)
        } else {
            span
        }
    };
    Some((hit, span))
}

fn component_call_in_statement(
    stmt: &Statement,
    ssa_stmt: &SsaStatement,
    ctx: TraceCtx<'_>,
) -> Option<(ExprHit, Span)> {
    let safe = match stmt {
        Statement::Call { .. } => true,
        Statement::AssignValue {
            name,
            tokens: Some(tokens),
            ..
        } => scalar_assignment_head(tokens, name, ctx.registry).is_some(),
        _ => false,
    };
    let ctx = TraceCtx {
        path_query_reads: (safe && ssa_stmt.uses.len() == 1 && ssa_stmt.may_defs.is_empty())
            .then_some(&ssa_stmt.uses),
        ..ctx
    };
    let versions = &ssa_stmt.uses;
    match stmt {
        Statement::Call {
            tokens: Some(tokens),
            ..
        }
        | Statement::Barrier {
            tokens: Some(tokens),
            ..
        } => check_component_call(
            tokens.words(),
            Some(stmt.canonical_command_or_source()),
            versions,
            ctx,
        ),
        Statement::AssignValue {
            tokens: Some(tokens),
            ..
        } => {
            let WordExpr::CommandSubstitution { spelling, source } = tokens.words().last()? else {
                return None;
            };
            let tokens = substitution_tokens(spelling, source.span.start(), ctx)?;
            check_component_call(tokens.words(), None, versions, ctx)
        }
        _ => None,
    }
}

/// Collect URI findings in evaluation order and track what the expression
/// can return on paths that complete successfully.
fn walk_expr(
    node: &ExprNode,
    ssa_versions: &HashMap<Symbol, Version>,
    ctx: TraceCtx<'_>,
    out: &mut Vec<ExprFinding>,
    depth: u32,
) -> ExpressionSuccess {
    use ExpressionSuccess::{NoValue, Truth, Unknown};

    if MAX_EXPR_NODE_DEPTH.exceeded(depth) {
        return Unknown;
    }
    let policy = FoldPolicy::from_registry(ctx.registry);
    let mut descend = |node: &ExprNode| walk_expr(node, ssa_versions, ctx, out, depth + 1);
    match node {
        ExprNode::Binary { op, left, right } => {
            if query_separator_presence_test(*op, left, right, ctx) {
                return Unknown;
            }
            let left_outcome = descend(left);
            if left_outcome == NoValue {
                return NoValue;
            }
            if let Some(required) = short_circuit_rhs(*op) {
                let decision = left_outcome.as_condition(left, policy).truth();
                if decision == Some(!required) {
                    return Truth(!required);
                }
                let right_outcome = descend(right).as_condition(right, policy);
                return if decision.is_some() {
                    right_outcome
                } else {
                    right_outcome.either(Truth(!required))
                };
            }
            if descend(right) == NoValue || literal_arithmetic_raises(node, policy) {
                return NoValue;
            }
            if let Some(hit) = check_expr_binary(*op, left, right, ssa_versions, ctx) {
                out.push(hit);
            }
            Unknown
        }
        ExprNode::Unary { op, operand } => {
            let outcome = descend(operand);
            if op.yields_boolean() {
                outcome.as_condition(operand, policy).negate()
            } else if outcome == NoValue {
                NoValue
            } else {
                Unknown
            }
        }
        ExprNode::Ternary {
            condition,
            true_branch,
            false_branch,
        } => {
            let condition_outcome = descend(condition).as_condition(condition, policy);
            match condition_outcome {
                NoValue => NoValue,
                Truth(true) => descend(true_branch).as_condition(true_branch, policy),
                Truth(false) => descend(false_branch).as_condition(false_branch, policy),
                Unknown => {
                    let when_true = descend(true_branch).as_condition(true_branch, policy);
                    let when_false = descend(false_branch).as_condition(false_branch, policy);
                    when_true.either(when_false)
                }
            }
        }
        ExprNode::Call { args, .. } => {
            if args.iter().any(|arg| descend(arg) == NoValue) {
                NoValue
            } else {
                Unknown
            }
        }
        ExprNode::Command { text, start, .. } => {
            if let Some(hit) = check_expr_command(text, *start, ssa_versions, ctx, out) {
                out.push(hit);
            }
            Unknown
        }
        ExprNode::Raw { text } => {
            // Some lowering paths use the default expression dialect.
            // Reparse to recover iRules-specific infix operators.
            let reparsed = parse_expr(text, Some("f5-irules"));
            if matches!(reparsed, ExprNode::Raw { .. }) {
                Unknown
            } else {
                descend(&reparsed)
            }
        }
        ExprNode::Literal { .. }
        | ExprNode::String { .. }
        | ExprNode::CompiledWord { .. }
        | ExprNode::Var { .. } => Unknown,
    }
}

// Statement-level detection: split / string match / string first

/// Return `(input_arg, separator)` from a `split` call, or `None`.
fn extract_split_info<S: std::hash::BuildHasher>(
    stmt: &Statement,
    ssa_stmt: &SsaStatement,
    sccp_values: Option<&HashMap<ValueKey, LatticeValue, S>>,
    ctx: TraceCtx<'_>,
) -> Option<(String, Option<String>)> {
    let ssa = ctx.ssa;
    match stmt {
        Statement::Call { command, args, .. }
            if decomposition(ctx.registry, command, args) == Some(Decomposition::Split) =>
        {
            if args.len() < 2 {
                return None;
            }
            let sep = resolve_literal(&args[1], sccp_values, &ssa_stmt.uses, ssa, ctx.config);
            Some((args[0].trim().to_owned(), sep))
        }
        Statement::AssignValue { value, .. } => {
            let value = value.trim();
            let (cmd, args) = parse_command_substitution_with_config(value, ctx.config)?;
            if decomposition(ctx.registry, &cmd, &args) != Some(Decomposition::Split) {
                return None;
            }
            if args.len() < 2 {
                return None;
            }
            let sep = resolve_literal(&args[1], sccp_values, &ssa_stmt.uses, ssa, ctx.config);
            Some((strip_tcl_quotes(&args[0]).to_owned(), sep))
        }
        _ => None,
    }
}

/// Detect `string match <pattern> $uri` or `string first <needle> $uri`.
/// Returns `(sub_command, pattern_or_needle, input_arg)` or `None`.
fn extract_string_match_info<S: std::hash::BuildHasher>(
    stmt: &Statement,
    ssa_stmt: &SsaStatement,
    sccp_values: Option<&HashMap<ValueKey, LatticeValue, S>>,
    ctx: TraceCtx<'_>,
) -> Option<(&'static str, Option<String>, String)> {
    let from_args = |cmd: &str,
                     args: &[String],
                     tokens: Option<&CommandTokens>|
     -> Option<(&'static str, Option<String>, String)> {
        let uses = &ssa_stmt.uses;
        match decomposition(ctx.registry, cmd, args)? {
            Decomposition::Match => {
                // string match ?-nocase? pattern string
                let mut remaining: &[String] = &args[1..];
                if remaining.first().is_some_and(|w| w == "-nocase") {
                    remaining = &remaining[1..];
                }
                if remaining.len() < 2 {
                    return None;
                }
                let pattern_index = args.len() - remaining.len();
                let pattern = if let Some(tokens) = tokens {
                    tokens
                        .words()
                        .get(pattern_index + 1)
                        .and_then(|word| command_operand_value(word, uses, ctx))
                } else {
                    resolve_literal(&remaining[0], sccp_values, uses, ctx.ssa, ctx.config)
                        .filter(|pattern| !pattern.contains('\\'))
                };
                Some((
                    "string match",
                    pattern,
                    strip_tcl_quotes(&remaining[1]).to_owned(),
                ))
            }
            Decomposition::First => {
                // string first needleString haystackString ?startIndex?
                if args.len() < 3 {
                    return None;
                }
                let needle = resolve_literal(&args[1], sccp_values, uses, ctx.ssa, ctx.config);
                Some((
                    "string first",
                    needle,
                    strip_tcl_quotes(&args[2]).to_owned(),
                ))
            }
            Decomposition::Split => None,
        }
    };

    match stmt {
        Statement::Call {
            command,
            args,
            tokens,
            ..
        } => from_args(command, args, tokens.as_ref()),
        Statement::AssignValue { value, .. } => {
            let value = value.trim();
            let (cmd, args) = parse_command_substitution_with_config(value, ctx.config)?;
            let tokens = substitution_tokens(value, 0, ctx);
            from_args(&cmd, &args, tokens.as_ref())
        }
        _ => None,
    }
}

// Main entry point

fn check_switch_components(
    stmt: &Statement,
    ssa_stmt: &SsaStatement,
    ctx: TraceCtx<'_>,
) -> Option<TaintWarning> {
    let Statement::Switch {
        subject,
        subject_braced: false,
        subject_span,
        arms,
        mode,
        nocase,
        patterns_braced,
        command,
        ..
    } = stmt
    else {
        return None;
    };
    let getter = arg_traces_to_uri_family(subject, ssa_stmt, ctx)?;
    let mut flags = RegexFlags::for_release(TclVersion::V8_4);
    flags.nocase = *nocase;
    let classify = |arm: &crate::ir::SwitchArm| {
        let pattern = if *patterns_braced {
            std::borrow::Cow::Borrowed(arm.pattern.as_str())
        } else {
            crate::value_transfer::recorded_word_value(
                &arm.pattern,
                arm.pattern_braced,
                &ctx.config,
            )?
        };
        match mode {
            SwitchMode::Regexp => classify_anchored_regex(&pattern, flags),
            SwitchMode::Glob => classify_glob_pattern(&pattern),
            SwitchMode::Exact => is_path_like(&pattern).then_some("path"),
        }
    };
    let (first, rest) = arms.split_first()?;
    let component = classify(first)?;
    if rest.iter().any(|arm| classify(arm) != Some(component)) {
        return None;
    }
    getter.sibling_name(ctx.families, component)?;
    Some(TaintWarning {
        span: *subject_span,
        variable: String::new(),
        sink_command: command.clone(),
        code: DiagCode::Irule3103,
        message: comparison_message(ctx.families, &getter, command, component),
        replacement: None,
        fixes: Vec::new(),
    })
}

/// Statement-level dispatch: emits warnings for `split` /
/// `string match` / `string first` / expression-eval calls and for
/// `set v [expr {…}]` assignments.
fn check_statement<S: std::hash::BuildHasher>(
    stmt: &Statement,
    ssa_stmt: &SsaStatement,
    expression_entry: ExpressionExistence<'_>,
    sccp_values: Option<&HashMap<ValueKey, LatticeValue, S>>,
    ctx: TraceCtx<'_>,
    warnings: &mut Vec<TaintWarning>,
) {
    let stmt_span = stmt.span();

    if let Some(warning) = check_switch_components(stmt, ssa_stmt, ctx) {
        warnings.push(warning);
        return;
    }

    check_nested_statement_path_queries(stmt, ssa_stmt, ctx, warnings);

    if let Some((hit, span)) = component_call_in_statement(stmt, ssa_stmt, ctx) {
        warnings.push(expr_warning(hit, span, ctx));
        return;
    }

    // 1. split detection.
    if let Some((input_arg, Some(sep))) = extract_split_info(stmt, ssa_stmt, sccp_values, ctx)
        && sep.chars().any(|c| QUERY_CHARS.contains(&c))
        && let Some(uri_cmd) = arg_traces_to_uri_family(&input_arg, ssa_stmt, ctx)
    {
        warnings.push(TaintWarning {
            span: stmt_span,
            variable: String::new(),
            sink_command: "split".to_owned(),
            code: DiagCode::Irule3103,
            message: split_message(ctx.families, &uri_cmd, &sep),
            replacement: None,
            fixes: Vec::new(),
        });
        return;
    }

    // 2. string match / string first.
    if let Some((sub_cmd, Some(pattern), input_arg)) =
        extract_string_match_info(stmt, ssa_stmt, sccp_values, ctx)
        && let Some(uri_cmd) = arg_traces_to_uri_family(&input_arg, ssa_stmt, ctx)
    {
        if sub_cmd == "string match" {
            if let Some(component) = classify_glob_pattern(&pattern) {
                warnings.push(TaintWarning {
                    span: stmt_span,
                    variable: String::new(),
                    sink_command: "string match".to_owned(),
                    code: DiagCode::Irule3103,
                    message: comparison_message(ctx.families, &uri_cmd, "string match", component),
                    replacement: None,
                    fixes: Vec::new(),
                });
            }
        } else if sub_cmd == "string first" && pattern.chars().any(|c| QUERY_CHARS.contains(&c)) {
            warnings.push(TaintWarning {
                span: stmt_span,
                variable: String::new(),
                sink_command: "string first".to_owned(),
                code: DiagCode::Irule3103,
                message: string_first_message(ctx.families, &uri_cmd, &pattern),
                replacement: None,
                fixes: Vec::new(),
            });
        }
    }

    check_expression_assignment(stmt, ssa_stmt, expression_entry, ctx, warnings);
}

fn check_nested_statement_path_queries(
    statement: &Statement,
    ssa_stmt: &SsaStatement,
    ctx: TraceCtx<'_>,
    warnings: &mut Vec<TaintWarning>,
) {
    let Some(ctx) = nested_path_query_context(ctx) else {
        return;
    };
    let (Statement::Call {
        tokens: Some(tokens),
        ..
    }
    | Statement::Barrier {
        tokens: Some(tokens),
        ..
    }
    | Statement::AssignValue {
        tokens: Some(tokens),
        ..
    }) = statement
    else {
        return;
    };
    let assignment;
    let root = if matches!(statement, Statement::AssignValue { .. }) {
        let Some(WordExpr::CommandSubstitution { spelling, source }) = tokens.words().last() else {
            return;
        };
        let Some(root) = checked_substitution_tokens(spelling, source.span.start(), ctx) else {
            return;
        };
        assignment = root;
        assignment.words()
    } else {
        tokens.words()
    };
    let mut hits = Vec::new();
    nested_direct_path_queries(root, ctx, &mut hits, 0);
    if !ssa_stmt.uses.is_empty()
        && ssa_stmt.may_defs.is_empty()
        && let Some(snapshot) = ctx.options.snapshot
        && match statement {
            Statement::AssignValue { name, .. } => {
                scalar_assignment_head(tokens, name, ctx.registry)
                    .is_some_and(|head| trusts_direct_binding(snapshot.cu, head))
            }
            Statement::Call { .. } => true,
            _ => false,
        }
        && let Some(escaping) = snapshot.escaping_names(ctx.registry)
    {
        let mut ordered = OrderedQueryFindings::default();
        let _ = saved_path_in_read_only_wrapper(
            root,
            escaping,
            TraceCtx {
                path_query_reads: Some(&ssa_stmt.uses),
                ..ctx
            },
            0,
            &mut ordered,
        );
        hits.extend(ordered.saved);
    }
    if !hits.is_empty() && statement_can_substitute(statement.span(), tokens, ctx) {
        warnings.extend(
            hits.into_iter()
                .map(|(hit, span)| expr_warning(hit, span, ctx)),
        );
    }
}

fn statement_can_substitute(span: Span, tokens: &CommandTokens, ctx: TraceCtx<'_>) -> bool {
    let Some(snapshot) = ctx.options.snapshot else {
        return false;
    };
    let Some(last) = tokens
        .words()
        .last()
        .and_then(|word| complete_source_word(word.source().span, ctx))
    else {
        return false;
    };
    let span = Span::new(span.start(), span.end().max(last.end()));
    // Tcl validates the entire command before performing its substitutions.
    snapshot
        .cu
        .source
        .get(snapshot.fu.abs_span(span).as_range())
        .is_some_and(|written| tcl_lexer::first_parse_cut(written, ctx.config).is_none())
}

fn check_expression_assignment(
    stmt: &Statement,
    ssa_stmt: &SsaStatement,
    expression_entry: ExpressionExistence<'_>,
    ctx: TraceCtx<'_>,
    warnings: &mut Vec<TaintWarning>,
) {
    let Statement::AssignExpr {
        expr,
        expr_base,
        command_binding,
        fallback_value,
        name,
        span,
        ..
    } = stmt
    else {
        return;
    };
    let ctx = TraceCtx {
        expression_base: expr_base.filter(|base| span.start() <= *base && *base < span.end()),
        ..ctx
    };
    // Assignment RHS reads precede the destination store. A computed
    // destination or a reachable effect in the RHS needs an ordered proof.
    let ordered = if crate::ir_helpers::expr_has_command(expr)
        && ssa_stmt.may_defs.is_empty()
        && !name.is_empty()
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && ctx
            .expression_base
            .is_some_and(|base| has_braced_expression_source(base, ctx))
        && let Some(binding) = command_binding
        && binding.identity == binding.name.trim_start_matches("::")
        && ctx
            .registry
            .get(&binding.identity)
            .is_some_and(|spec| spec.lowering_hook == Some(LoweringHookId::Expr))
        && let Some(snapshot) = ctx.options.snapshot
        && trusts_direct_binding(snapshot.cu, &binding.name)
    {
        let existence = (snapshot.is_fresh_procedure()
            && trusted_expression_setter(snapshot, *span, name, fallback_value, ctx))
        .then_some(expression_entry);
        ordered_query_findings(expr, &ssa_stmt.uses, existence, ctx)
    } else {
        None
    };
    emit_expression_warnings(expr, &ssa_stmt.uses, *span, ordered, ctx, warnings);
}

fn trusted_expression_setter(
    snapshot: &SnapshotContext<'_>,
    span: Span,
    name: &str,
    value: &str,
    ctx: TraceCtx<'_>,
) -> bool {
    let Some(written) = snapshot
        .cu
        .source
        .get(snapshot.fu.abs_span(span).as_range())
    else {
        return false;
    };
    let Some(tokens) = single_command_tokens(written, span.start(), ctx) else {
        return false;
    };
    let Some(head) = scalar_assignment_head(&tokens, name, ctx.registry) else {
        return false;
    };
    matches!(&tokens.words()[2], WordExpr::CommandSubstitution { spelling, .. } if spelling == value)
        && trusts_direct_binding(snapshot.cu, head)
}

fn emit_expression_warnings(
    expr: &ExprNode,
    versions: &HashMap<Symbol, Version>,
    fallback: Span,
    ordered: Option<OrderedQueryFindings>,
    ctx: TraceCtx<'_>,
    warnings: &mut Vec<TaintWarning>,
) {
    let mut hits = Vec::new();
    walk_expr(expr, versions, ctx, &mut hits, 0);
    let reachable_inline = ordered
        .as_ref()
        .filter(|proof| proof.saw_unbound)
        .and_then(|proof| proof.reachable_inline.as_ref());
    warnings.extend(hits.into_iter().filter_map(|finding| {
        match finding {
            ExprFinding::Other(hit, span) => Some(expr_warning(hit, span.unwrap_or(fallback), ctx)),
            ExprFinding::InlinePathQuery(hit, span) => reachable_inline
                .is_none_or(|reachable| reachable.contains(&span))
                .then(|| expr_warning(hit, span, ctx)),
        }
    }));
    if let Some(ordered) = ordered {
        warnings.extend(
            ordered
                .saved
                .into_iter()
                .map(|(hit, span)| expr_warning(hit, span, ctx)),
        );
    }
}

/// Branch-condition expression walk: `if { [HTTP::uri] starts_with … }`.
fn check_branch_terminator(
    block_id: BlockId,
    block: &crate::cfg::Block,
    ssa_block: &crate::ssa::SsaBlock,
    ctx: TraceCtx<'_>,
    warnings: &mut Vec<TaintWarning>,
) {
    let Some(Terminator::Branch {
        condition,
        span: Some(span),
        condition_base,
        ..
    }) = &block.terminator
    else {
        return;
    };

    let ctx = TraceCtx {
        expression_base: condition_base.filter(|base| is_braced_condition(*span, *base, ctx)),
        ..ctx
    };
    if !crate::ir_helpers::expr_has_command(condition) {
        emit_expression_warnings(
            condition,
            &ssa_block.exit_versions,
            *span,
            None,
            ctx,
            warnings,
        );
        return;
    }
    // The marker summarizes substitutions across the whole expression.
    // Read its incoming facts so a later operand cannot affect an earlier
    // read. Connection-scoped handlers can inherit bindings.
    let condition_entry = ctx
        .options
        .snapshot
        .filter(|snapshot| ctx.expression_base.is_some() && snapshot.is_fresh_procedure())
        .and_then(|_| ctx.cfg.condition_owners.get(span))
        .map(|owner| ssa_block.condition_start(*span, owner.command));
    let existence = match condition_entry {
        Some(ConditionStart::AtTerminator) => {
            Some(ExpressionExistence::At(ExistencePoint::Exit(block_id)))
        }
        Some(ConditionStart::BeforeMarker(index, marker)) => {
            Some(ExpressionExistence::BeforeEffects {
                before: ExistencePoint::Before(block_id, index),
                untouched: ExistencePoint::Exit(block_id),
                marker,
            })
        }
        Some(ConditionStart::Ambiguous) | None => None,
    };
    let ordered = ordered_query_findings(condition, &ssa_block.exit_versions, existence, ctx);
    emit_expression_warnings(
        condition,
        &ssa_block.exit_versions,
        *span,
        ordered,
        ctx,
        warnings,
    );
}

fn is_braced_condition(span: Span, base: u32, ctx: TraceCtx<'_>) -> bool {
    ctx.cfg.condition_owners.contains_key(&span)
        && span.start().checked_add(1) == Some(base)
        && has_braced_expression_source(base, ctx)
}

fn has_braced_expression_source(base: u32, ctx: TraceCtx<'_>) -> bool {
    base.checked_sub(1).is_some_and(|opening| {
        ctx.options.snapshot.is_some_and(|snapshot| {
            snapshot
                .cu
                .source
                .as_bytes()
                .get(snapshot.fu.abs_pos(opening) as usize)
                == Some(&b'{')
        })
    })
}

// Incoming versions describe saved and inline query operands when every
// reachable operand in the expression is read-only.
fn ordered_query_findings(
    condition: &ExprNode,
    versions: &HashMap<Symbol, Version>,
    existence: Option<ExpressionExistence<'_>>,
    ctx: TraceCtx<'_>,
) -> Option<OrderedQueryFindings> {
    let snapshot = ctx.options.snapshot?;
    ctx.expression_base?;
    if ctx.options.path_query_bindings_trusted != Some(true)
        || !crate::var_refs::condition_has_builtin_operators(condition, 0)
    {
        return None;
    }
    let escaping = snapshot.escaping_names(ctx.registry)?;
    let versions = existence.map_or(Cow::Borrowed(versions), |point| {
        point.incoming_reads(versions)
    });
    let ctx = TraceCtx {
        path_query_reads: Some(&versions),
        ..ctx
    };
    let mut hits = OrderedQueryFindings {
        reachable_inline: existence.map(|_| HashSet::new()),
        ..OrderedQueryFindings::default()
    };
    let mut read_only = true;
    crate::var_refs::visit_expression_operands_before_error(
        condition,
        FoldPolicy::from_registry(ctx.registry),
        &mut |operand, _| {
            if !read_only {
                return false;
            }
            read_only = match operand {
                ExprNode::Literal { .. } => true,
                ExprNode::String { text, .. } => {
                    crate::expr_ast::fixed_string_operand(text).is_some()
                }
                ExprNode::Var { text, .. } => {
                    let name = crate::value_provenance::pure_copy_source(text, ctx.config)
                        .filter(|name| !name.contains(':') && !escaping.contains(*name));
                    read_only = name.is_some();
                    let unbound = name.is_some_and(|name| {
                        let (Some(existence), Some(symbol)) = (existence, ctx.ssa.var_symbol(name))
                        else {
                            return false;
                        };
                        matches!(
                            snapshot.fu.existence(symbol, existence.point(symbol)),
                            FactView::Domain(DomainFact::Existence(Existence::Unbound))
                        )
                    });
                    hits.saw_unbound |= unbound;
                    return unbound;
                }
                ExprNode::Command { text, start, .. } => {
                    collect_expression_path_query(text, *start, escaping, ctx, &mut hits).is_some()
                }
                _ => false,
            };
            false
        },
    );
    read_only.then_some(hits)
}

fn collect_expression_path_query(
    text: &str,
    offset: u32,
    escaping: &HashSet<String>,
    ctx: TraceCtx<'_>,
    hits: &mut OrderedQueryFindings,
) -> Option<()> {
    let start = expr_operand_span(text, offset, ctx)?.start();
    let tokens = checked_substitution_tokens(text, start, ctx)?;
    if tcl_lexer::first_parse_cut(text, ctx.config).is_some() {
        return None;
    }
    saved_path_query_call(tokens.words(), escaping, ctx, 0, hits)
}

// Success proves the call is read-only, even when the query input cannot
// be traced to a saved path.
fn saved_path_query_call(
    words: &[WordExpr],
    escaping: &HashSet<String>,
    ctx: TraceCtx<'_>,
    depth: u32,
    hits: &mut OrderedQueryFindings,
) -> Option<()> {
    let [WordExpr::Literal { text: head, .. }, args @ ..] = words else {
        return None;
    };
    let Some((NativeEvalId::UriQuery, command)) = component_command(ctx.registry, head) else {
        return saved_path_in_read_only_wrapper(words, escaping, ctx, depth, hits);
    };
    if let Some(reachable) = &mut hits.reachable_inline
        && let Some((_, span)) = inline_path_query(words, ctx)
    {
        reachable.insert(span);
        return Some(());
    }
    let (name, span) = scalar_query_subject(args, ctx.config)?;
    if escaping.contains(name) {
        return None;
    }
    let component = if args.len() == 1 {
        "query"
    } else {
        "parameter"
    };
    if let Some((getter, span)) = saved_path_read(name, span, ctx) {
        hits.saved
            .push(((getter, command.to_owned(), component.to_owned()), span));
    }
    Some(())
}

fn saved_path_in_read_only_wrapper(
    words: &[WordExpr],
    escaping: &HashSet<String>,
    ctx: TraceCtx<'_>,
    depth: u32,
    hits: &mut OrderedQueryFindings,
) -> Option<()> {
    if depth >= MAX_NESTED_PATH_QUERY_DEPTH {
        return None;
    }
    let [WordExpr::Literal { text: head, .. }, args @ ..] = words else {
        return None;
    };
    if !trusts_direct_binding(ctx.options.snapshot?.cu, head) {
        return None;
    }
    let spec = ctx.registry.get(head)?;
    if spec
        .traits
        .intersects(Traits::EVALUATES_CODE | Traits::CREATES_BARRIER)
    {
        return None;
    }
    let list_of_args = matches!(
        spec.semantics,
        SemanticsDeclaration::Declared(semantics)
            if matches!(semantics.route(), EvalRoute::Direct { id: NativeEvalId::ListOfArgs })
    );
    let args = if list_of_args {
        let arguments: Vec<_> = args
            .iter()
            .map(crate::registry_invocation::invocation_word)
            .collect();
        let resolved = ctx
            .registry
            .resolve_structured_invocation(
                InvocationWords::structured(InvocationWord::Literal(head), &arguments),
                ctx.registry.own_surface_query(),
            )
            .resolved()?;
        let semantics = resolved.semantics;
        if !matches!(
            semantics.value.route(),
            Some(EvalRoute::Direct {
                id: NativeEvalId::ListOfArgs
            })
        ) || !semantics.traits.contains(Traits::PURE)
            || semantics
                .traits
                .intersects(Traits::EVALUATES_CODE | Traits::CREATES_BARRIER)
            || semantics.mutator
        {
            return None;
        }
        args
    } else {
        let [
            WordExpr::Literal {
                text: operation, ..
            },
            args @ ..,
        ] = args
        else {
            return None;
        };
        let subcommand =
            spec.resolve_subcommand_for_dialect(operation, ctx.registry.own_surface_query())?;
        if subcommand.name != operation
            || !subcommand.pure
            || subcommand.mutator
            || args.len() != usize::from(subcommand.arity.min)
            || !(subcommand.byte_array_effect == ByteArrayEffect::CaseFolds
                || matches!(
                    subcommand.semantic_operation,
                    Some(SemanticOperationId::Intrinsic(
                        IntrinsicId::StringEqual | IntrinsicId::StringCompare
                    ))
                ))
        {
            return None;
        }
        args
    };
    // These forms accept arbitrary string values. Each wrapper has at most
    // one evaluating argument, so literal siblings cannot change the input
    // or raise a substitution error before the nested read.
    let mut child = None;
    for arg in args {
        match arg {
            WordExpr::Literal { .. } | WordExpr::BracedLiteral { .. } => {}
            WordExpr::CommandSubstitution { spelling, source } if child.is_none() => {
                child = Some(checked_substitution_tokens(
                    spelling,
                    source.span.start(),
                    ctx,
                )?);
            }
            _ => return None,
        }
    }
    if let Some(tokens) = child {
        return saved_path_query_call(tokens.words(), escaping, ctx, depth + 1, hits);
    }
    Some(())
}

pub(crate) fn trusts_direct_binding(
    cu: &crate::compilation_unit::CompilationUnit,
    head: &str,
) -> bool {
    let mutations = &cu.command_mutations;
    mutations.observed_binding_is_the_builtin(head)
        && mutations.trusts_proc_binding(head)
        // A relative head can also resolve against an enclosing namespace.
        && (head.starts_with("::") || !cu.procedures.keys().any(|name| {
            name.strip_suffix(head).is_some_and(|prefix| prefix.ends_with("::"))
        }))
}

/// Find IRULE3103 warnings: patterns where `*::uri` should be `*::path`
/// or `*::query`.
///
/// Dialect-gated: returns an empty vector unless `dialect` is
/// `"f5-irules"` / `"irules"`. Also no-ops when the registry has no
/// `*::uri` family (i.e. no `HTTP::path` / `HTTP::query` siblings).
#[must_use]
pub fn find_uri_split_suggestions<S, B>(
    cfg: &CfgFunction,
    ssa: &SsaFunction,
    sccp_values: Option<&HashMap<ValueKey, LatticeValue, S>>,
    executable_blocks: &HashSet<BlockId, B>,
    registry: &CommandRegistry,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
) -> Vec<TaintWarning>
where
    S: std::hash::BuildHasher,
    B: std::hash::BuildHasher,
{
    find_uri_split_suggestions_inner(
        cfg,
        ssa,
        sccp_values,
        executable_blocks,
        registry,
        dialect,
        UriAnalysisOptions::default(),
    )
}

/// Find URI suggestions for a function with whole-module binding evidence.
#[must_use]
pub fn find_uri_split_suggestions_for_function(
    fu: &crate::compilation_unit::FunctionUnit,
    registry: &CommandRegistry,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
    cu: &crate::compilation_unit::CompilationUnit,
) -> Vec<TaintWarning> {
    find_uri_split_suggestions_for_function_with_version(fu, registry, dialect, cu, None)
}

/// Find URI suggestions with whole-module binding evidence and a target release.
#[must_use]
pub fn find_uri_split_suggestions_for_function_with_version(
    fu: &crate::compilation_unit::FunctionUnit,
    registry: &CommandRegistry,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
    cu: &crate::compilation_unit::CompilationUnit,
    bigip_version: Option<&str>,
) -> Vec<TaintWarning> {
    if !is_irules_dialect(dialect) {
        return Vec::new();
    }
    let heads = ["HTTP::path", "URI::query", "HTTP::uri", "HTTP::query"];
    let trusted = heads.iter().all(|head| trusts_direct_binding(cu, head));
    let snapshot = SnapshotContext {
        fu,
        cu,
        escaping: std::cell::OnceCell::new(),
    };
    find_uri_split_suggestions_inner(
        &fu.cfg,
        &fu.ssa,
        Some(&fu.sccp.values),
        &fu.sccp.executable_blocks,
        registry,
        dialect,
        UriAnalysisOptions {
            bigip_version,
            path_query_bindings_trusted: Some(trusted),
            snapshot: Some(&snapshot),
        },
    )
}

fn find_uri_split_suggestions_inner<S, B>(
    cfg: &CfgFunction,
    ssa: &SsaFunction,
    sccp_values: Option<&HashMap<ValueKey, LatticeValue, S>>,
    executable_blocks: &HashSet<BlockId, B>,
    registry: &CommandRegistry,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
    options: UriAnalysisOptions<'_>,
) -> Vec<TaintWarning>
where
    S: std::hash::BuildHasher,
    B: std::hash::BuildHasher,
{
    if !is_irules_dialect(dialect) {
        return Vec::new();
    }
    let families = uri_families(registry);
    if families.is_empty() {
        return Vec::new();
    }

    let def_sites = build_def_site_map(ssa);
    let phi_index = build_phi_index(ssa);
    let constant = |key: ValueKey| match sccp_values?.get(&key)? {
        LatticeValue::Const(value) => crate::value_transfer::const_text(value),
        _ => None,
    };
    let ctx = TraceCtx {
        cfg,
        options,
        path_query_reads: None,
        expression_base: None,
        registry,
        ssa,
        families: &families,
        def_sites: &def_sites,
        phi_index: &phi_index,
        config: tcl_lexer::LexerConfig::for_profile(dialect),
        constants: &constant,
    };

    let mut warnings: Vec<TaintWarning> = Vec::new();
    for block_id in executable_blocks {
        let Some(block) = cfg.blocks.get(block_id) else {
            continue;
        };
        let Some(ssa_block) = ssa.blocks.get(block_id) else {
            continue;
        };

        for (idx, ssa_stmt) in ssa_block.statements.iter().enumerate() {
            if idx >= block.statements.len() {
                continue;
            }
            let before = ExistencePoint::Before(*block_id, idx);
            let expression_entry = idx
                .checked_sub(1)
                .filter(|&marker| {
                    crate::ssa::word_effects_host(&ssa_block.statements, marker) == Some(idx)
                })
                .map_or(ExpressionExistence::At(before), |marker| {
                    ExpressionExistence::BeforeEffects {
                        before: ExistencePoint::Before(*block_id, marker),
                        untouched: before,
                        marker: &ssa_block.statements[marker],
                    }
                });
            check_statement(
                &block.statements[idx],
                ssa_stmt,
                expression_entry,
                sccp_values,
                ctx,
                &mut warnings,
            );
        }

        check_branch_terminator(*block_id, block, ssa_block, ctx, &mut warnings);
    }

    // Deduplicate warnings that share the same span, sink, and message.
    let mut seen: HashSet<(Span, String, String)> = HashSet::new();
    let mut deduped: Vec<TaintWarning> = Vec::with_capacity(warnings.len());
    for w in warnings {
        let key = (w.span, w.sink_command.clone(), w.message.clone());
        if seen.insert(key) {
            deduped.push(w);
        }
    }
    deduped
}

// Tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compilation_unit::CompilationUnit;

    fn registry() -> CommandRegistry {
        let mut r = CommandRegistry::build_default();
        r.load_irules();
        r
    }

    /// Run the IRULE3103 pass over `source` under the iRules dialect.
    fn warnings_for(source: &str) -> Vec<TaintWarning> {
        warnings_for_dialect(source, Some(tcl_dialect::DialectProfile::irules()))
    }

    /// `walk_expr` recurses once per
    /// `ExprNode` level, so it needs a depth cap. A tree built
    /// directly is unbounded (the Pratt parser caps its own output at 256)
    /// and empirically overflowed the native stack (SIGABRT) in the low
    /// thousands of levels on a 2 MiB thread. 3000 is past that crash range
    /// and past `MAX_EXPR_NODE_DEPTH` (256); the assertion is that it returns
    /// at all.
    #[test]
    fn deeply_nested_walk_expr_survives() {
        let r = registry();
        let cu = CompilationUnit::build_for("set v 5", &r, false);
        let fu = &cu.top_level;
        let families = uri_families(&r);
        let def_sites: HashMap<ValueKey, (BlockId, usize)> = HashMap::new();
        let phi_index: HashMap<ValueKey, Phi> = HashMap::new();
        let ctx = TraceCtx {
            cfg: &fu.cfg,
            options: UriAnalysisOptions::default(),
            path_query_reads: None,
            expression_base: None,
            registry: &r,
            ssa: &fu.ssa,
            families: &families,
            def_sites: &def_sites,
            phi_index: &phi_index,
            config: tcl_lexer::LexerConfig::default(),
            constants: &|_| None,
        };
        let uses: HashMap<Symbol, u32> = HashMap::new();
        let mut node = ExprNode::Var {
            text: "$v".into(),
            name: "v".into(),
            start: 0,
            end: 2,
        };
        for _ in 0..3000 {
            node = ExprNode::Unary {
                op: crate::expr_ast::UnaryOp::Not,
                operand: Box::new(node),
            };
        }
        let mut hits = Vec::new();
        walk_expr(&node, &uses, ctx, &mut hits, 0);
    }

    fn warnings_for_dialect(
        source: &str,
        dialect: Option<&'static tcl_dialect::DialectProfile>,
    ) -> Vec<TaintWarning> {
        let r = registry();
        let cu = CompilationUnit::build_for(source, &r, false);
        let mut out: Vec<TaintWarning> = Vec::new();
        for fu in cu.analysable_functions() {
            out.extend(find_uri_split_suggestions_for_function(
                fu, &r, dialect, &cu,
            ));
        }
        out
    }

    // registry-derived URI families

    #[test]
    fn uri_families_includes_http() {
        let r = registry();
        let families = uri_families(&r);
        let http = families.get("HTTP::uri").expect("HTTP::uri family");
        assert_eq!(http.0.as_deref(), Some("HTTP::path"));
        assert_eq!(http.1.as_deref(), Some("HTTP::query"));
    }

    #[test]
    fn uri_families_empty_under_tcl_dialect() {
        // Plain Tcl registry — no iRules commands loaded.
        let r = CommandRegistry::build_default();
        assert!(uri_families(&r).is_empty());
    }

    // split detection

    #[test]
    fn split_uri_on_question_mark_fires() {
        let ws = warnings_for(
            r#"set uri [HTTP::uri]
set parts [split $uri "?"]"#,
        );
        assert_eq!(ws.len(), 1, "expected one IRULE3103, got {ws:?}");
        assert_eq!(ws[0].code, DiagCode::Irule3103);
        assert!(ws[0].message.contains("HTTP::path"));
        assert!(ws[0].message.contains("HTTP::query"));
    }

    /// Regression for the AssignValue-side namespace-qualified-split
    /// gap: `[::split …]` inside a `set`
    /// must fire IRULE3103 the same way `[split …]` does. The Call
    /// branch already accepted both forms; the `AssignValue` branch
    /// wrongly required the bare name.
    #[test]
    fn split_namespace_qualified_in_command_substitution_fires() {
        let ws = warnings_for(
            r#"set uri [HTTP::uri]
set parts [::split $uri "?"]"#,
        );
        assert_eq!(ws.len(), 1, "expected one IRULE3103, got {ws:?}");
        assert_eq!(ws[0].code, DiagCode::Irule3103);
    }

    /// Sibling regression: `[::string match …]` inside a `set` must
    /// also fire. Same gap shape as the split case.
    #[test]
    fn string_match_namespace_qualified_in_command_substitution_fires() {
        let ws = warnings_for(
            r#"set uri [HTTP::uri]
set m [::string match "/api/*" $uri]"#,
        );
        assert_eq!(ws.len(), 1, "expected one IRULE3103, got {ws:?}");
        assert_eq!(ws[0].code, DiagCode::Irule3103);
        assert!(ws[0].message.contains("HTTP::path"));
    }

    #[test]
    fn conditional_uri_merged_with_livein_does_not_fire() {
        // `uri` is `[HTTP::uri]` only on one branch; on the other it keeps its
        // parameter (live-in, version-0) value. The phi merge is therefore NOT
        // provably a single URI getter, so IRULE3103 must NOT fire — dropping
        // the version-0 operand would mis-attribute it to HTTP::uri.
        let ws = warnings_for(
            r#"proc handle {uri flag} {
    if {$flag} {
        set uri [HTTP::uri]
    }
    set parts [split $uri "?"]
}"#,
        );
        assert!(
            ws.is_empty(),
            "no IRULE3103 for a live-in-merged value, got {ws:?}"
        );
    }

    #[test]
    fn split_uri_on_ampersand_fires() {
        let ws = warnings_for(
            r#"set uri [HTTP::uri]
set parts [split $uri "&"]"#,
        );
        assert_eq!(ws.len(), 1);
        assert!(ws[0].message.contains("HTTP::query"));
    }

    #[test]
    fn split_uri_on_question_and_ampersand_fires() {
        let ws = warnings_for(
            r#"set uri [HTTP::uri]
set parts [split $uri "?&"]"#,
        );
        assert_eq!(ws.len(), 1);
        assert!(ws[0].message.contains("HTTP::path"));
        assert!(ws[0].message.contains("HTTP::query"));
    }

    #[test]
    fn split_inline_command_substitution_fires() {
        let ws = warnings_for(r#"set parts [split [HTTP::uri] "?"]"#);
        assert_eq!(ws.len(), 1);
    }

    #[test]
    fn split_non_uri_clean() {
        let ws = warnings_for(
            r#"set x "foo?bar"
set parts [split $x "?"]"#,
        );
        assert!(ws.is_empty(), "expected clean, got {ws:?}");
    }

    #[test]
    fn split_http_path_clean() {
        let ws = warnings_for(
            r#"set p [HTTP::path]
set parts [split $p "?"]"#,
        );
        assert!(ws.is_empty(), "expected clean, got {ws:?}");
    }

    #[test]
    fn split_uri_on_slash_clean() {
        let ws = warnings_for(
            r#"set uri [HTTP::uri]
set parts [split $uri "/"]"#,
        );
        assert!(ws.is_empty(), "expected clean, got {ws:?}");
    }

    #[test]
    fn split_through_copy_propagation_fires() {
        let ws = warnings_for(
            r#"set uri [HTTP::uri]
set copy $uri
set parts [split $copy "?"]"#,
        );
        assert_eq!(ws.len(), 1);
    }

    #[test]
    fn split_uri_setter_form_clean() {
        // `HTTP::uri /new` is the setter form, not a getter origin.
        let ws = warnings_for(
            r#"HTTP::uri "/new"
set parts [split [HTTP::uri /path] "?"]"#,
        );
        assert!(ws.is_empty(), "expected clean, got {ws:?}");
    }

    #[test]
    fn split_under_tcl_dialect_clean() {
        let ws = warnings_for_dialect(
            r#"set x "foo"
set parts [split $x "?"]"#,
            Some(tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile()),
        );
        assert!(ws.is_empty());
    }

    #[test]
    fn split_under_no_dialect_clean() {
        let ws = warnings_for_dialect(
            r#"set uri [HTTP::uri]
set parts [split $uri "?"]"#,
            None,
        );
        assert!(ws.is_empty());
    }

    // expression-operator detection

    #[test]
    fn starts_with_path_pattern_fires_inline() {
        let ws = warnings_for(r#"if { [HTTP::uri] starts_with "/api" } { log local0. x }"#);
        assert_eq!(ws.len(), 1, "got {ws:?}");
        assert!(ws[0].message.contains("HTTP::path"));
        assert!(ws[0].message.contains("starts_with"));
    }

    /// A quoted operand substitutes, so `"/api$v"` is not the literal the
    /// classification reads; the hint declines it (#2227, found in review).
    #[test]
    fn starts_with_a_substituting_operand_is_not_read_as_a_literal() {
        let ws = warnings_for(r#"if { [HTTP::uri] starts_with "/api$v" } { log local0. x }"#);
        assert!(ws.is_empty(), "got {ws:?}");
        let ws = warnings_for(r"if { [HTTP::uri] starts_with {/api} } { log local0. x }");
        assert_eq!(ws.len(), 1, "a braced operand is still literal: {ws:?}");
    }

    #[test]
    fn starts_with_path_pattern_fires_via_variable() {
        let ws = warnings_for(
            r#"set uri [HTTP::uri]
if { $uri starts_with "/api" } { log local0. x }"#,
        );
        assert_eq!(ws.len(), 1, "got {ws:?}");
        assert!(ws[0].message.contains("HTTP::path"));
    }

    #[test]
    fn normalized_path_suggestion_preserves_the_getter_option() {
        for source in [
            r#"if { [HTTP::uri -normalized] starts_with "/api/" } { log local0. x }"#,
            r#"set uri [HTTP::uri -normalized]
if { $uri starts_with "/api/" } { log local0. x }"#,
        ] {
            let ws = warnings_for(source);
            assert_eq!(ws.len(), 1, "got {ws:?}");
            assert!(ws[0].message.contains("HTTP::path -normalized"));
        }
    }

    #[test]
    fn ends_with_extension_fires() {
        let ws = warnings_for(r#"if { [HTTP::uri] ends_with ".html" } { log local0. x }"#);
        assert_eq!(ws.len(), 1, "got {ws:?}");
        assert!(ws[0].message.contains("HTTP::path"));
    }

    #[test]
    fn contains_query_param_fires() {
        let ws = warnings_for(r#"if { [HTTP::uri] contains "&key=" } { log local0. x }"#);
        assert_eq!(ws.len(), 1, "got {ws:?}");
        assert!(ws[0].message.contains("HTTP::query"));
    }

    #[test]
    fn contains_equals_query_fires() {
        let ws = warnings_for(r#"if { [HTTP::uri] contains "user=test" } { log local0. x }"#);
        assert_eq!(ws.len(), 1, "got {ws:?}");
        assert!(ws[0].message.contains("HTTP::query"));
    }

    #[test]
    fn matches_glob_path_fires() {
        let ws = warnings_for(r#"if { [HTTP::uri] matches_glob "/api/*" } { log local0. x }"#);
        assert_eq!(ws.len(), 1, "got {ws:?}");
        assert!(ws[0].message.contains("HTTP::path"));
    }

    #[test]
    fn matches_glob_query_fires() {
        let ws = warnings_for(r#"if { [HTTP::uri] matches_glob "*&key=*" } { log local0. x }"#);
        assert_eq!(ws.len(), 1, "got {ws:?}");
        assert!(ws[0].message.contains("HTTP::query"));
    }

    #[test]
    fn non_uri_expression_clean() {
        let ws = warnings_for(
            r#"set p [HTTP::path]
if { $p starts_with "/api" } { log local0. x }"#,
        );
        assert!(ws.is_empty(), "got {ws:?}");
    }

    #[test]
    fn ambiguous_operand_clean() {
        let ws = warnings_for(r#"if { [HTTP::uri] contains "something" } { log local0. x }"#);
        assert!(ws.is_empty(), "got {ws:?}");
    }

    // string match / string first

    #[test]
    fn string_match_path_pattern_fires() {
        let ws = warnings_for(
            r#"set uri [HTTP::uri]
set m [string match "/api/*" $uri]"#,
        );
        assert_eq!(ws.len(), 1, "got {ws:?}");
        assert!(ws[0].message.contains("HTTP::path"));
    }

    /// Regression (dialect-blind `parse_command_substitution` shim removal):
    /// the `[…]` value of a `set` is re-read here, and that re-read must use
    /// the *document's* grammar, not the plain-Tcl default.
    ///
    /// Under the iRules grammar a word that started with `{` ends at its
    /// closing brace and the next character begins a new word, so
    /// `{/api/*}{x}` is **two** words: the `string match` pattern is
    /// `{/api/*}` and the *input* word is the literal `{x}` — nothing traces
    /// back to `HTTP::uri`, so no IRULE3103 is due. Read under the default
    /// grammar it is one word, `$uri` lands in the input position, and the
    /// check reports a suggestion the document never justifies.
    #[test]
    fn string_match_assignment_reads_words_under_the_document_grammar() {
        let ws = warnings_for(
            r"set uri [HTTP::uri]
set m [string match {/api/*}{x} $uri]",
        );
        assert!(
            ws.is_empty(),
            "the `}}{{` word break leaves `$uri` out of the input position, got {ws:?}"
        );
        // Control: the same call with a single pattern word does fire, so the
        // silence above is the word split, not a dead check.
        let control = warnings_for(
            r"set uri [HTTP::uri]
set m [string match {/api/*} $uri]",
        );
        assert_eq!(
            control.len(),
            1,
            "control expected one IRULE3103, got {control:?}"
        );
    }

    #[test]
    fn string_match_query_pattern_fires() {
        let ws = warnings_for(
            r#"set uri [HTTP::uri]
set m [string match "*&key=*" $uri]"#,
        );
        assert_eq!(ws.len(), 1, "got {ws:?}");
        assert!(ws[0].message.contains("HTTP::query"));
    }

    #[test]
    fn string_first_question_mark_fires() {
        let ws = warnings_for(
            r#"set uri [HTTP::uri]
set pos [string first "?" $uri]"#,
        );
        assert_eq!(ws.len(), 1, "got {ws:?}");
        let msg = &ws[0].message;
        assert!(
            msg.contains("HTTP::path") || msg.contains("HTTP::query"),
            "expected HTTP::path/HTTP::query in {msg:?}",
        );
    }

    #[test]
    fn string_match_non_uri_clean() {
        let ws = warnings_for(
            r#"set p [HTTP::path]
set m [string match "/api/*" $p]"#,
        );
        assert!(ws.is_empty(), "got {ws:?}");
    }

    #[test]
    fn string_match_ambiguous_pattern_clean() {
        let ws = warnings_for(
            r#"set uri [HTTP::uri]
set m [string match "*something*" $uri]"#,
        );
        assert!(ws.is_empty(), "got {ws:?}");
    }

    #[test]
    fn string_match_in_if_condition_fires() {
        let ws = warnings_for(
            r#"set uri [HTTP::uri]
if { [string match "/static/*" $uri] } { log local0. x }"#,
        );
        assert_eq!(ws.len(), 1, "got {ws:?}");
        assert!(ws[0].message.contains("HTTP::path"));
    }

    #[test]
    fn string_first_query_separator_presence_is_not_decomposition() {
        let ws = warnings_for(
            r#"set uri [HTTP::uri]
if { [string first "?" $uri] >= 0 } { log local0. x }
if { -1 == [string first {?} $uri] } { log local0. x }
if { [string first {?} $uri] != -1 } { log local0. x }"#,
        );
        assert!(ws.is_empty(), "got {ws:?}");
        let ws = warnings_for(
            r#"set uri [HTTP::uri]
set afterSeparator [expr { [string first "?" $uri] + 1 }]"#,
        );
        assert_eq!(ws.len(), 1, "got {ws:?}");
        assert!(ws[0].message.contains("an explicit empty query"));
    }

    // glob / regex classifier edge cases

    #[test]
    fn glob_question_mark_is_wildcard_not_query() {
        let ws = warnings_for(
            r#"set uri [HTTP::uri]
set m [string match "/api/??" $uri]"#,
        );
        assert_eq!(ws.len(), 1, "got {ws:?}");
        assert!(ws[0].message.contains("HTTP::path"));
    }

    // pattern classifier unit tests

    #[test]
    fn classify_glob_pattern_recognises_path() {
        assert_eq!(classify_glob_pattern("/api/*"), Some("path"));
        assert_eq!(classify_glob_pattern("*/static/*"), Some("path"));
    }

    #[test]
    fn classify_glob_pattern_recognises_query() {
        assert_eq!(classify_glob_pattern("*key=*"), Some("query"));
        assert_eq!(classify_glob_pattern("*&foo*"), Some("query"));
    }

    #[test]
    fn classify_glob_pattern_question_mark_is_ambiguous() {
        // ? is a glob wildcard, not a query separator.
        assert_eq!(classify_glob_pattern("foo?bar"), None);
    }

    #[test]
    fn classify_regex_pattern_handles_anchors() {
        assert_eq!(classify_regex_pattern("^/api/"), Some("path"));
        assert_eq!(classify_regex_pattern(r"\Akey="), Some("query"));
        assert_eq!(classify_regex_pattern(r"foo\?bar"), None);
    }

    #[test]
    fn is_path_like_basics() {
        assert!(is_path_like("/foo"));
        assert!(is_path_like(".html"));
        assert!(!is_path_like("?key=v"));
        assert!(!is_path_like("&key=v"));
        assert!(!is_path_like("k=v"));
    }

    #[test]
    fn is_query_like_basics() {
        assert!(is_query_like("?key=v"));
        assert!(is_query_like("&key=v"));
        assert!(is_query_like("k=v"));
        assert!(!is_query_like("/foo"));
    }

    #[test]
    fn identical_comparisons_in_a_condition_mark_both_uri_getters() {
        let source = r#"if { [HTTP::uri] starts_with "/api" || [HTTP::uri] starts_with "/api" } { log local0. x }"#;
        let expected: Vec<_> = source
            .match_indices("[HTTP::uri]")
            .map(|(start, word)| {
                Span::new(
                    u32::try_from(start).unwrap(),
                    u32::try_from(start + word.len()).unwrap(),
                )
            })
            .collect();
        let warnings = warnings_for(source);
        let spans: Vec<_> = warnings.iter().map(|warning| warning.span).collect();
        assert_eq!(spans, expected, "{warnings:?}");
    }
}
