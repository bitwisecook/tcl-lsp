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

//! Type propagation over the SSA graph.
//!
//! Computes a `TypeLattice` for every SSA value by iterating
//! to a fixed point over the CFG in SCCP-executable-block order.
//!
//! The pass is intentionally conservative: it only assigns a `Known`
//! type when the assignment is unambiguous (constant, `incr`, pure var
//! ref, or command with a declared `return_type`). Everything else
//! remains `Unknown` or widens to `Overdefined`.
//!
//! ## Inputs
//!
//! - `cfg` — control-flow graph.
//! - `ssa` — SSA form with phi nodes and statement use/def maps.
//! - `sccp` — SCCP result providing `executable_blocks` and
//!   `executable_edges` so unreachable branches don't widen types.
//! - `registry` — command registry for return-type look-ups.
//!
//! ## Output
//!
//! A `HashMap<ValueKey, TypeLattice>` mapping each `(name, version)`
//! pair to its inferred type. Values not present in the map are
//! implicitly `Unknown`.

use std::collections::HashMap;
use std::collections::HashSet;

use tcl_dialect::NumberSyntax;
use tcl_registry::{CommandRegistry, ReturnElements, TclType, VarElementsEffect, VarWriteTyping};
use tcl_syntax::number::{Number, ParseFlags, parse_whole_with};

use crate::analyses::{ConstValue, LatticeValue};
use crate::cfg::{BlockId, Function as CfgFunction, Terminator};
use crate::depth_guard::MAX_EXPR_NODE_DEPTH;
use crate::expr_ast::{BinOp, ExprNode, UnaryOp};
use crate::ir::Statement;
use crate::naming::normalise_var_name;
use crate::sccp::SccpResult;
use crate::shimmer::hints::is_pure_intrep;
use crate::ssa::{SsaFunction, Symbol, ValueKey};
use crate::types::{
    Elements, MAX_EXACT_ELEMENTS, TypeKind, TypeLattice, TypeShape, join_elements, shape_join,
    type_join,
};
use crate::value_shapes::{is_pure_var_ref, parse_command_substitution_with_config};

/// The numeric-literal grammar of `registry`'s dialect profile.
///
/// The registry the lattice pipeline runs under is the dialect-selected one
/// (`registry_for_dialect`), so its profile is where the numeral grammar comes
/// from — the same source [`crate::tcl_expr_eval::FoldPolicy::from_registry`]
/// reads. A hand-assembled registry with no profile (unit tests, dialect-free
/// helpers) falls back to `Tcl90`, matching
/// [`crate::codegen::CodegenCtx::numbers`].
///
/// Explicit, never `tcl_syntax::number`'s thread-local ambient: the LSP types
/// documents of several dialects in one process, and ambient state would let one
/// document's grammar decide another's literals.
#[must_use]
fn numbers_of(registry: &CommandRegistry) -> NumberSyntax {
    registry.numbers()
}

/// The integer-tower shape of a Tcl integer literal under `numbers` —
/// [`TypeShape::Int`] when the value fits a wide (`i64`), [`TypeShape::Bignum`]
/// beyond it (`9223372036854775808`, `0xFFFFFFFFFFFFFFFF` — promotion is by
/// magnitude, never wrapping; see docs type-tracking.md). `None` when
/// the text is not, in its entirety, an integer numeral of the target release.
///
/// The grammar is the shared one ([`tcl_syntax::number`]), so which spellings
/// exist follows the release: `0x` always, `0o`/`0b` from 8.5, `0d` and `_`
/// separators from 9.0, and a bare leading zero is octal up to 8.6 but decimal
/// from 9.0. A prefix the release lacks is not a prefix (`0o17` is a bareword
/// under 8.4), and radix-invalid digits (`0o8`, `0xZZ`) are never a numeral.
/// `integer_only` mirrors `TCL_PARSE_INTEGER_ONLY`: a fractional part is
/// trailing junk, so `1.5` yields `None` here and is classified as a double by
/// the caller.
#[must_use]
fn int_literal_shape(s: &str, numbers: NumberSyntax) -> Option<TypeShape> {
    let flags = ParseFlags {
        integer_only: true,
        ..ParseFlags::for_syntax(numbers)
    };
    match parse_whole_with(s, flags)? {
        Number::Int(_) => Some(TypeShape::Int),
        Number::Big { .. } => Some(TypeShape::Bignum),
        Number::Double(_) | Number::Nan { .. } => None,
    }
}

/// Whether `s` carries the `0o`/`0O` octal prefix — the one integer spelling
/// the **set-statement** classifier deliberately holds back as `String` while
/// the expr classifier calls it an `Int`.
///
/// The divergence is intentional and pinned by tests (`0o17` is `String` after
/// `set x 0o17`, `Int` inside `expr {0o17}`): a `set` stores a pure string whose
/// canonical stringified intrep (`15`) differs from the source text, whereas the
/// expr lexer tokenises the word as a number outright. Only the *spelling* is
/// held back here; whether that spelling is a numeral at all is still the
/// release's business (under 8.4 there is no `0o` prefix, so such a word is a
/// bareword and would be `String` anyway).
#[must_use]
fn has_octal_prefix(s: &str) -> bool {
    let body = s.strip_prefix(['+', '-']).unwrap_or(s);
    // number-drift-ok: this recognises the `0o` *spelling* to apply the
    // intrep divergence above, not to parse a numeral — the value and its
    // validity still come from `int_literal_shape`'s dialect-aware parse. A
    // release that lacks the prefix classifies such a word `String` either way,
    // so the answer does not depend on the grammar.
    body.starts_with("0o") || body.starts_with("0O")
}

/// Classify a literal string as its Tcl intrep type (set-statement context),
/// reading numerals under `numbers` — the target release's grammar.
fn literal_type(text: &str, numbers: NumberSyntax) -> TypeLattice {
    let s = text.trim();
    if !has_octal_prefix(s)
        && let Some(shape) = int_literal_shape(s, numbers)
    {
        return TypeLattice::of_shape(shape);
    }
    if matches!(
        parse_whole_with(s, ParseFlags::for_syntax(numbers)),
        Some(Number::Double(_) | Number::Nan { .. })
    ) {
        return TypeLattice::of(TclType::Double);
    }
    // Case-insensitive boolean check (full spellings — the literal
    // classifier's would-commit convention; prefixes commit only at use).
    if tcl_syntax::boolean::is_boolean_full_word(s) {
        return TypeLattice::of(TclType::Boolean);
    }
    TypeLattice::of(TclType::String)
}

/// Classify a literal's type in **expr context**, reading numerals under
/// `numbers`.
///
/// The expr parser tokenises every integer spelling the release has — decimal,
/// hex (`0xff`), octal (`0o15`), binary (`0b1010`), `0d` decimal and
/// `_`-separated forms in 9.0 — as an integer (`Tcl_GetInt` accepts them), so
/// they all map to `Int`. This is the key divergence from the set-statement
/// [`literal_type`], where a `0o…` spelling stays `String` (its canonical
/// stringified intrep differs from the source text). A literal that is not a
/// number of this release degrades to `Numeric` — an `expr` always yields a
/// number — rather than to `String`.
fn expr_literal_type(text: &str, numbers: NumberSyntax) -> TypeLattice {
    let s = text.trim();
    // Boolean first (full spellings — see `literal_type`).
    if tcl_syntax::boolean::is_boolean_full_word(s) {
        return TypeLattice::of(TclType::Boolean);
    }
    // One pass of the shared grammar covers the whole numeric tower: the
    // integer rungs (wide / bignum), doubles, and `Inf`/`NaN`. Anything the
    // release does not read as a number at all — `08` under the 8.x octal
    // rule, `0d99` before 9.0 — is `Numeric`, not a wrongly-narrowed `Double`.
    match parse_whole_with(s, ParseFlags::for_syntax(numbers)) {
        Some(Number::Int(_)) => TypeLattice::of(TclType::Int),
        Some(Number::Big { .. }) => TypeLattice::of_shape(TypeShape::Bignum),
        Some(Number::Double(_) | Number::Nan { .. }) => TypeLattice::of(TclType::Double),
        None => TypeLattice::of(TclType::Numeric),
    }
}

/// The enclosing namespace of a (possibly qualified) function name —
/// `"::ns::Foo"` → `"::ns"`, `"::Foo"` / `"::top"` → `"::"`.  Used to resolve
/// a relative constructor head against its call-site namespace.
fn function_namespace(qname: &str) -> String {
    match qname.rsplit_once("::") {
        Some((ns, _)) if !ns.is_empty() => ns.to_string(),
        _ => "::".to_string(),
    }
}

/// Type a registry-declared class constructor call as `OBJECT(class)` when
/// its head resolves
/// to a known class, else `OVERDEFINED`.  The relative head is resolved as-is,
/// `::`-prefixed, and against the call-site `namespace` (so `[Foo new]` inside
/// `namespace eval ns` types as `OBJECT(::ns::Foo)`).
///
/// `known_classes` carries **no deletion or lifetime information** — it is
/// the raw signature-scan class set, and this module (a flow-insensitive
/// per-symbol type inference reached from three internal sites, none of
/// which has a call-site offset to hand) has nowhere to put one. A class
/// this file later `rename`s away therefore still types its constructor
/// result here. Consumers that turn an `OBJECT(class)` into a *diagnostic*
/// must apply the liveness gate themselves — `var_command.rs`'s
/// `aggregate_object_types` does, at file-end granularity, for W308.
/// Consumers that only use the type internally (SCCP shape
/// selection, codegen hints) are unaffected: a dead class's constructor
/// raises at runtime, so no correct program reaches them.
fn constructor_object_type<S: std::hash::BuildHasher>(
    registry: &CommandRegistry,
    command: &str,
    args: &[&str],
    known_classes: &HashSet<String, S>,
    namespace: &str,
) -> TypeLattice {
    let is_ctor_spelling = args
        .first()
        .is_some_and(|word| registry.is_possible_class_construction_word(word));
    if is_ctor_spelling && !known_classes.is_empty() {
        if known_classes.contains(command) {
            return TypeLattice::object_of(command);
        }
        let qualified = if command.starts_with("::") {
            command.to_string()
        } else {
            format!("::{command}")
        };
        if known_classes.contains(&qualified) {
            return TypeLattice::object_of(qualified);
        }
        if namespace != "::" && !command.starts_with("::") {
            let ns_qualified =
                crate::naming::normalise_qualified_name(&format!("{namespace}::{command}"));
            if known_classes.contains(&ns_qualified) {
                return TypeLattice::object_of(ns_qualified);
            }
        }
    }
    // Do not infer `object_of` from the `new` spelling alone.
    TypeLattice::overdefined()
}

/// Return the type produced by a known command's return value.
///
/// Checks the command spec's `return_type` field, with subcommand
/// support.  ``pub(crate)`` rather than ``pub`` so the helper
/// stays an internal API surface — only the analyser-side
/// W307 / W308 emitter consumes it today.
#[must_use]
pub(crate) fn return_type_for_command<S: std::hash::BuildHasher>(
    registry: &CommandRegistry,
    command: &str,
    args: &[&str],
    known_classes: &HashSet<String, S>,
    namespace: &str,
) -> TypeLattice {
    let Some(spec) = registry.get(command) else {
        // Not a registered built-in — recognise a TclOO / snit constructor
        // (`Foo new` / `Foo create x` / `Foo %AUTO%` / `Widget .path`) whose
        // head names a known class, typing it `OBJECT(::ns::Foo)` — but not
        // `object_of` from the `new` spelling alone.
        return constructor_object_type(registry, command, args, known_classes, namespace);
    };

    // Resolved against this call, not just the command: `regexp -inline`
    // returns the matched substrings as a list where a bare `regexp` returns
    // a match count.  Subcommand dispatch and the per-form
    // refinement both live in `return_type_for_call`, so the taint sanitiser
    // test and the shimmer byte-array check cannot disagree with this.
    match spec.return_type_for_call(args) {
        Some(t) => TypeLattice::of(t),
        None => TypeLattice::overdefined(),
    }
    // NB: a registry naming-factory (`struct::graph ?name?`) is deliberately
    // *not* typed `OBJECT(class)` in the SSA lattice here.  The W307/W308
    // object-dispatch checks aggregate `fu.types` object-insensitively across
    // procs (`var_command::aggregate_object_types`), so lattice-typing a
    // factory result would leak a handle's class from one proc to a same-named
    // untyped var in another (regressing FP-OBJ-04).  The factory-return
    // provenance lives instead in `object_types::object_handle_classes` (a
    // highlight/callback-only, imprecision-tolerant map), which harvests these
    // factories syntactically without feeding the diagnostic aggregate.
}

/// Infer the type produced by an expression AST node.
///
/// Numeric operators always produce a numeric type; string comparison
/// operators produce boolean; variable references look up the known
/// type from `var_types`.
#[must_use]
fn infer_expr_type(
    node: &ExprNode,
    var_types: &HashMap<String, TypeLattice>,
    depth: u32,
    numbers: NumberSyntax,
) -> TypeLattice {
    // Native-stack safety net: `ExprNode` operator trees are
    // walked with one native frame per nesting level. Past the cap, give up
    // conservatively with `overdefined` — the same "any type / can't tell"
    // top this function already returns for opaque `Command`/`Raw` nodes, so
    // no caller narrows a type it shouldn't.
    if MAX_EXPR_NODE_DEPTH.exceeded(depth) {
        return TypeLattice::overdefined();
    }
    match node {
        ExprNode::Literal { text, .. } => expr_literal_type(text, numbers),

        ExprNode::CompiledWord { text, .. }
            if parse_whole_with(text, ParseFlags::for_syntax(numbers)).is_some() =>
        {
            expr_literal_type(text, numbers)
        }

        ExprNode::String { .. } | ExprNode::CompiledWord { .. } => TypeLattice::of(TclType::String),

        ExprNode::Var { name, .. } => {
            let base = normalise_var_name(name);
            var_types
                .get(base)
                .cloned()
                .unwrap_or_else(TypeLattice::unknown)
        }

        ExprNode::Binary {
            op, left, right, ..
        } => {
            match op {
                // BITWISE / shift → always Int (Tcl `expr` coerces the
                // operands to integers), never the weaker Numeric that
                // arithmetic yields.
                BinOp::LShift | BinOp::RShift | BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor => {
                    TypeLattice::of(TclType::Int)
                }

                // LOGICAL / COMPARISON → always Boolean.  The
                // six iRules string predicates (`contains` / `starts_with`
                // / `ends_with` / `equals` / `matches_glob` /
                // `matches_regex`) plus the word-logical `and` / `or` used
                // to fall through `_ => overdefined()`.
                BinOp::And
                | BinOp::Or
                | BinOp::WordAnd
                | BinOp::WordOr
                | BinOp::Eq
                | BinOp::Ne
                | BinOp::Lt
                | BinOp::Le
                | BinOp::Gt
                | BinOp::Ge
                | BinOp::StrEq
                | BinOp::StrNe
                | BinOp::StrLt
                | BinOp::StrLe
                | BinOp::StrGt
                | BinOp::StrGe
                | BinOp::In
                | BinOp::Ni
                | BinOp::Contains
                | BinOp::StartsWith
                | BinOp::EndsWith
                | BinOp::StrEquals
                | BinOp::Matches
                | BinOp::MatchesGlob
                | BinOp::MatchesRegex => TypeLattice::of(TclType::Boolean),

                // ARITHMETIC / DIVISION → `_arithmetic_result` over the
                // operand types, but only when both are `Known`;
                // otherwise Numeric.
                BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Mod | BinOp::Pow => {
                    let lt = infer_expr_type(left, var_types, depth + 1, numbers);
                    let rt = infer_expr_type(right, var_types, depth + 1, numbers);
                    if lt.kind() == TypeKind::Known && rt.kind() == TypeKind::Known {
                        arithmetic_result(&lt, &rt)
                    } else {
                        TypeLattice::of(TclType::Numeric)
                    }
                }
            }
        }

        ExprNode::Unary { op, operand, .. } => match op {
            // Arithmetic sign is identity (same intrep as the operand);
            // bitwise NOT always coerces to `Int` (`~$double` → Int);
            // logical NOT yields `Boolean`.'
            // `UnaryOpKind` BITWISE arm (`~` was grouped with
            // the identity ops and leaked the operand's `Double`).
            UnaryOp::Neg | UnaryOp::Pos => infer_expr_type(operand, var_types, depth + 1, numbers),
            UnaryOp::BitNot => TypeLattice::of(TclType::Int),
            UnaryOp::Not | UnaryOp::WordNot => TypeLattice::of(TclType::Boolean),
        },

        ExprNode::Ternary {
            true_branch,
            false_branch,
            ..
        } => {
            let tt = infer_expr_type(true_branch, var_types, depth + 1, numbers);
            let ft = infer_expr_type(false_branch, var_types, depth + 1, numbers);
            type_join(&tt, &ft)
        }

        // Math-function calls resolve through the expr-function table
        // — `sqrt($x)` is Double, `int(...)` is Int, etc.
        ExprNode::Call { function, args, .. } => {
            expr_call_type(function, args, var_types, depth, numbers)
        }

        // Command substitutions and raw/unrecognised expression text
        // need the registry (or runtime context) to resolve. Without it
        // we over-approximate to overdefined; the outer
        // evaluate_type_def handles command-sub type resolution where the
        // registry is in scope.
        ExprNode::Command { .. } | ExprNode::Raw { .. } => TypeLattice::overdefined(),
    }
}

/// INT op INT → INT
/// (boolean counts as int), DOUBLE anywhere → DOUBLE, otherwise
/// NUMERIC.  Callers guarantee both operand types are `Known`.
fn arithmetic_result(lt: &TypeLattice, rt: &TypeLattice) -> TypeLattice {
    match (lt.tcl_type(), rt.tcl_type()) {
        (Some(TclType::Int | TclType::Boolean), Some(TclType::Int | TclType::Boolean)) => {
            TypeLattice::of(TclType::Int)
        }
        (Some(TclType::Double), _) | (_, Some(TclType::Double)) => TypeLattice::of(TclType::Double),
        _ => TypeLattice::of(TclType::Numeric),
    }
}

/// Resolve a Tcl `expr` math-function call to its result type, from the
/// function's class in the shared math-function table
/// ([`tcl_syntax::expr::mathfunc::result_class`]): a fixed class is its type,
/// a function whose result is one of its operands (`abs`, `max`, `min`) takes
/// their join, and a name no release defines is conservatively `Numeric`.
fn expr_call_type(
    function: &str,
    args: &[ExprNode],
    var_types: &HashMap<String, TypeLattice>,
    depth: u32,
    numbers: NumberSyntax,
) -> TypeLattice {
    use tcl_syntax::expr::mathfunc::{MathResultClass, result_class};
    match result_class(function) {
        MathResultClass::Int => TypeLattice::of(TclType::Int),
        MathResultClass::Float => TypeLattice::of(TclType::Double),
        MathResultClass::Bool => TypeLattice::of(TclType::Boolean),
        // `depth` is the level of the enclosing `Call` node; its args are one
        // level deeper; `infer_expr_type` guards the cap itself.
        MathResultClass::Numeric => {
            let mut operands = args.iter().map(|arg| {
                let inferred = infer_expr_type(arg, var_types, depth + 1, numbers);
                if inferred.shapes().is_empty()
                    || inferred.shapes().iter().any(|shape| {
                        !matches!(
                            shape.coarse(),
                            TclType::Int | TclType::Double | TclType::Numeric | TclType::Boolean
                        )
                    })
                {
                    // These functions convert string operands before returning them.
                    TypeLattice::of(TclType::Numeric)
                } else {
                    inferred
                }
            });
            match operands.next() {
                Some(first) => operands.fold(first, |acc, next| type_join(&acc, &next)),
                None => TypeLattice::of(TclType::Numeric),
            }
        }
        MathResultClass::Any => TypeLattice::of(TclType::Numeric),
    }
}

/// True when `command` (with `args`) creates a scope alias — see
/// [`crate::var_scoping::is_scope_alias_call`], the shared recogniser.
///
/// Such a statement imports an externally-determined variable whose intrep
/// lives in another scope, so its def must widen to `Overdefined` rather
/// than take the command's nominal (`String`) return type — otherwise a
/// use-site / merge shimmer check fires on a nominally-`String`-typed
/// alias.
fn is_scope_alias_call(registry: &CommandRegistry, command: &str, args: &[String]) -> bool {
    crate::var_scoping::is_scope_alias_call(registry, command, args)
}

/// The tracked [`TypeLattice`] of the SSA value `name` reads at this site, or
/// `None` when it is unversioned / untyped.
fn lookup_var_type(
    name: &str,
    uses: &HashMap<Symbol, u32>,
    types: &HashMap<ValueKey, TypeLattice>,
    ssa: &SsaFunction,
) -> Option<TypeLattice> {
    let sym = ssa.var_symbol(name)?;
    let ver = type_version(ssa, sym, *uses.get(&sym)?, types);
    if ver == 0 {
        return None;
    }
    types.get(&(sym, ver)).cloned()
}

/// Retain executable type provenance only when no widening fact owns the key.
fn type_version(
    ssa: &SsaFunction,
    symbol: Symbol,
    version: u32,
    types: &HashMap<ValueKey, TypeLattice>,
) -> u32 {
    if types.contains_key(&(symbol, version)) {
        version
    } else {
        ssa.binding_version(symbol, version)
    }
}

/// Shared, read-only context for the word-shape / element-inference helpers —
/// everything a value word's type depends on at one program point.
struct WordTypingCtx<'a, S: std::hash::BuildHasher> {
    uses: &'a HashMap<Symbol, u32>,
    /// The resolved context this function's registry answers under, when
    /// the registry carries a profile — the I4 binding proof for the
    /// spec-fact specialisations below (`None` for a hand-assembled,
    /// profile-less registry: the obligation is `NotRequired`).
    context: Option<&'a tcl_registry::model::ResolvedContext>,
    types: &'a HashMap<ValueKey, TypeLattice>,
    /// SCCP constants at this point — purity evidence (a numeric-typed
    /// literal is still a pure string) and constant list/index values for
    /// element facts.
    values: &'a HashMap<ValueKey, LatticeValue>,
    registry: &'a CommandRegistry,
    known_classes: &'a HashSet<String, S>,
    namespace: &'a str,
    ssa: &'a SsaFunction,
    /// The target release's numeric-literal grammar, derived once from the
    /// dialect-selected registry in [`propagate_types`] and threaded to every
    /// literal classifier — see [`numbers_of`].
    numbers: NumberSyntax,
    /// What the run reads of the module beyond this function.
    module: ModuleTyping<'a>,
}

/// What a type run reads of the module beyond its own function: the
/// module's procedures, for the element type a call to one of them returns
/// (#2612), and whether the run asked for them.
#[derive(Clone, Copy)]
pub(crate) struct ModuleTyping<'a> {
    /// The module's procedures, where the caller holds them.
    procedures: Option<&'a crate::interprocedural::ModuleProcedures<'a>>,
    /// The qualified name of the function being typed.
    function: &'a str,
    /// Set when a word asked for a procedure of the module: a run without
    /// them then answers less than one with them
    /// ([`crate::sccp::SccpResult::reads_module`]).
    asked: &'a std::cell::Cell<bool>,
}

impl<S: std::hash::BuildHasher> WordTypingCtx<'_, S> {
    /// The dialect's lexer view, for reading a word's `$` references.
    fn lexer_config(&self) -> tcl_lexer::LexerConfig {
        tcl_lexer::LexerConfig::for_profile(self.registry.profile())
    }

    /// The SCCP constant of `name` at this site, when tracked.
    fn const_of(&self, name: &str) -> Option<&LatticeValue> {
        let sym = self.ssa.var_symbol(name)?;
        let ver = *self.uses.get(&sym)?;
        if ver == 0 {
            return None;
        }
        self.values.get(&(sym, ver))
    }
}

/// The shape a builder argument *word* contributes as a container element,
/// or `None` when no shape claim is defensible for downstream checks.
///
/// Faithful to the runtime's by-reference elements (see docs
/// type-tracking.md): a container shares its argument objects, so a
/// **committed** source keeps its intrep inside the container —
/// `[list [expr {2**20}] x]` genuinely holds an int, `[list [C new]]` an
/// object. A **pure** source (a literal word, an interpolation, a
/// still-pure variable, a string-returning command) contributes a pure
/// string whose downstream conversion validity depends on its *value* — a
/// fact the type lattice cannot carry per element — so those positions stay
/// agnostic rather than invite the FP classes either concrete claim brings
/// (FP-SH-17 pins `lassign {1 2 3}` targets silent in both arithmetic and
/// string comparisons). The purity split is [`is_pure_intrep`] — the same
/// predicate the shimmer suppression uses.
fn element_word_shape<S: std::hash::BuildHasher>(
    ctx: &WordTypingCtx<'_, S>,
    word: &str,
) -> Option<TypeShape> {
    let stripped = word.trim();
    if stripped.starts_with("{*}") {
        return None;
    }
    if is_pure_var_ref(stripped, ctx.lexer_config()) {
        let name = normalise_var_name(stripped);
        let t = lookup_var_type(name, ctx.uses, ctx.types, ctx.ssa)?;
        let shape = t.single_shape()?.clone();
        if is_pure_intrep(shape.coarse(), ctx.const_of(name)) {
            return None;
        }
        return Some(shape);
    }
    if stripped.starts_with('[') && stripped.ends_with(']') {
        let shape = value_word_type(ctx, stripped).single_shape()?.clone();
        // A string-returning command (`string trim`, `format`) yields a pure
        // result — no committed intrep enters the container.
        if is_pure_intrep(shape.coarse(), None) {
            return None;
        }
        return Some(shape);
    }
    // Bare literal or interpolation: a fresh pure string object of known
    // spelling but per-element-untracked value.
    None
}

/// Element facts for a builder's result, per the registry's
/// [`ReturnElements`] declaration. `None` when the fact does not apply to
/// this call shape (a multi-level `dict get`, an unknown container).
fn return_elements_lattice<S: std::hash::BuildHasher>(
    ctx: &WordTypingCtx<'_, S>,
    fact: ReturnElements,
    args: &[&str],
) -> Option<TypeLattice> {
    match fact {
        ReturnElements::ListOfArgs { from } => {
            let words = args.get(usize::from(from)..).unwrap_or(&[]);
            Some(TypeLattice::of_shape(TypeShape::List(
                build_exact_elements(ctx, words),
            )))
        }
        ReturnElements::DictOfPairs { from } => {
            let words = args.get(usize::from(from)..).unwrap_or(&[]);
            // Values are the odd offsets of the key/value pairs.
            let value_words: Vec<&str> = words.iter().skip(1).step_by(2).copied().collect();
            Some(TypeLattice::of_shape(TypeShape::Dict(uniform_elements_of(
                ctx,
                &value_words,
            ))))
        }
        ReturnElements::ElementOf { container_arg } => {
            // Single-step retrieval only: exactly one index/key word after
            // the container (`lindex $l $i`, `dict get $d $k`).
            let container_idx = usize::from(container_arg);
            if args.len() != container_idx + 2 {
                return None;
            }
            let container = args.get(container_idx)?;
            if !is_pure_var_ref(container, ctx.lexer_config()) {
                return None;
            }
            let name = normalise_var_name(container);
            let t = lookup_var_type(name, ctx.uses, ctx.types, ctx.ssa)?;
            let elements = t.elements()?;
            // A constant integer index resolves an Exact position; any
            // other index falls back to the uniform bound.
            let index_word = args.get(container_idx + 1)?;
            let shape = constant_index(ctx, index_word)
                .and_then(|i| elements.shape_at(i).cloned())
                .or_else(|| elements.uniform_shape())?;
            Some(TypeLattice::of_shape(shape))
        }
        ReturnElements::SubListOf { container_arg } => {
            let container = args.get(usize::from(container_arg))?;
            if !is_pure_var_ref(container, ctx.lexer_config()) {
                return None;
            }
            let name = normalise_var_name(container);
            let elements = lookup_var_type(name, ctx.uses, ctx.types, ctx.ssa)?
                .elements()?
                .uniform_shape()
                .map_or(Elements::Unknown, |u| Elements::Uniform(Box::new(u)));
            Some(TypeLattice::of_shape(TypeShape::List(elements)))
        }
    }
}

/// `Exact` per-position elements for a builder's argument words, widening to
/// a uniform bound (or no facts) past [`MAX_EXACT_ELEMENTS`] or on an
/// `{*}`-expansion word (whose element count is unknown).
fn build_exact_elements<S: std::hash::BuildHasher>(
    ctx: &WordTypingCtx<'_, S>,
    words: &[&str],
) -> Elements {
    if words.iter().any(|w| w.trim().starts_with("{*}")) {
        return uniform_elements_of(ctx, words);
    }
    if words.len() > MAX_EXACT_ELEMENTS {
        return uniform_elements_of(ctx, words);
    }
    Elements::Exact(words.iter().map(|w| element_word_shape(ctx, w)).collect())
}

/// The uniform element bound of a word set: the single-shape join of every
/// word's shape, or no facts when any word is shapeless / unjoinable.
fn uniform_elements_of<S: std::hash::BuildHasher>(
    ctx: &WordTypingCtx<'_, S>,
    words: &[&str],
) -> Elements {
    let mut acc: Option<TypeShape> = None;
    for word in words {
        // `{*}$expansion` contributes its *list's* element shapes, which are
        // unknown here — no uniform claim survives.
        let word = word.trim();
        let shape = if let Some(expanded) = word.strip_prefix("{*}") {
            let Some(TypeShape::List(elements)) = (if is_pure_var_ref(expanded, ctx.lexer_config())
            {
                lookup_var_type(normalise_var_name(expanded), ctx.uses, ctx.types, ctx.ssa)
                    .and_then(|t| t.single_shape().cloned())
            } else {
                None
            }) else {
                return Elements::Unknown;
            };
            match elements.uniform_shape() {
                Some(u) => u,
                None => return Elements::Unknown,
            }
        } else {
            match element_word_shape(ctx, word) {
                Some(s) => s,
                None => return Elements::Unknown,
            }
        };
        acc = Some(match acc {
            None => shape,
            Some(prev) => match shape_join(&prev, &shape) {
                Some(joined) => joined,
                None => return Elements::Unknown,
            },
        });
    }
    match acc {
        Some(shape) => Elements::Uniform(Box::new(shape)),
        None => Elements::Unknown,
    }
}

/// The constant element index a retrieval word denotes: a literal integer
/// (`lindex $l 0`) or a `$var` whose SCCP constant is an integer.
fn constant_index<S: std::hash::BuildHasher>(
    ctx: &WordTypingCtx<'_, S>,
    word: &str,
) -> Option<usize> {
    let word = word.trim();
    if let Ok(i) = word.parse::<usize>() {
        return Some(i);
    }
    if is_pure_var_ref(word, ctx.lexer_config())
        && let Some(LatticeValue::Const(ConstValue::Int(i))) =
            ctx.const_of(normalise_var_name(word))
    {
        return usize::try_from(*i).ok();
    }
    None
}

/// The evolved container shape after an in-place element write —
/// `lappend var v…` / `dict set var … v` — per the registry's
/// [`VarElementsEffect`]. Generalises the old object-only element-class
/// harvesting: every element shape flows, so `lappend l [C new]` still
/// yields `List<OBJECT(C)*>` and `lappend l [list 1]` now yields real
/// element facts too.
fn var_elements_effect_lattice<S: std::hash::BuildHasher>(
    ctx: &WordTypingCtx<'_, S>,
    effect: VarElementsEffect,
    target: &str,
    args: &[&str],
    base: usize,
) -> TypeLattice {
    let (container_ctor, value_words): (fn(Elements) -> TypeShape, &[&str]) = match effect {
        VarElementsEffect::AppendsListElements { values_from } => (
            TypeShape::List,
            args.get(base + usize::from(values_from)..).unwrap_or(&[]),
        ),
        VarElementsEffect::SetsDictValue => (
            TypeShape::Dict,
            args.len()
                .checked_sub(1)
                .map_or(&[][..], |last| &args[last..]),
        ),
        VarElementsEffect::ListifiesDictValue => (TypeShape::Dict, &[]),
        VarElementsEffect::ExtendsDictValuesByName { values_from } => (
            TypeShape::Dict,
            args.get(base + usize::from(values_from)..).unwrap_or(&[]),
        ),
    };

    let prior = prior_container_elements(ctx, target);
    let evolved = match effect {
        VarElementsEffect::AppendsListElements { .. } => {
            append_list_elements(ctx, prior, value_words)
        }
        // Dict values: join the new value shape into the prior uniform
        // bound — per-key tracking is out of scope (type-tracking.md).
        // Only the single-key `dict set var key value` carries the leaf
        // word's shape; a nested path stores a *dict* under the first key
        // (`dict get $d outer` is a dict — tclsh-verified), so the
        // contribution is a Dict wrapper with unknown structure.
        VarElementsEffect::SetsDictValue => {
            let single_key = args.len().saturating_sub(base) == 3;
            let incoming = if single_key {
                uniform_elements_of(ctx, value_words)
            } else {
                Elements::Uniform(Box::new(TypeShape::Dict(Elements::Unknown)))
            };
            match prior {
                Some(prior) => join_elements(&prior, &incoming),
                None => incoming,
            }
        }
        // `dict append` concatenates: value intreps do not survive, but an
        // object's dispatch identity (the objref text) does — only
        // object-class shapes flow into the bound (the collection-of-objects
        // pattern); anything else contributes no
        // element fact.
        VarElementsEffect::ExtendsDictValuesByName { .. } => {
            let incoming = uniform_elements_of(ctx, value_words);
            let object_only = match &incoming {
                Elements::Uniform(shape) if matches!(**shape, TypeShape::Object(_)) => {
                    Some(incoming.clone())
                }
                _ => None,
            };
            match (prior, object_only) {
                (Some(prior), Some(inc)) => join_elements(&prior, &inc),
                (Some(prior), None) => prior,
                (None, Some(inc)) => inc,
                (None, None) => Elements::Unknown,
            }
        }
        // `dict lappend`: the key's value becomes a list (a prior scalar
        // becomes element 0), so the wrapper is the fact and the element
        // shapes stay unknown.
        VarElementsEffect::ListifiesDictValue => {
            let incoming = Elements::Uniform(Box::new(TypeShape::List(Elements::Unknown)));
            match prior {
                Some(prior) => join_elements(&prior, &incoming),
                None => incoming,
            }
        }
    };
    TypeLattice::of_shape(container_ctor(evolved))
}

/// The target variable's element facts *before* this write: its tracked
/// container elements, or — for a pure list-shaped constant (`set l {a b};
/// lappend l c`) — the parsed literal's per-position pure-string elements.
/// `None` when nothing is known (including an uninitialised accumulator).
fn prior_container_elements<S: std::hash::BuildHasher>(
    ctx: &WordTypingCtx<'_, S>,
    target: &str,
) -> Option<Elements> {
    if let Some(t) = lookup_var_type(target, ctx.uses, ctx.types, ctx.ssa) {
        if t.kind() == crate::types::TypeKind::Overdefined {
            return Some(Elements::Unknown);
        }
        if let Some(e) = t.elements() {
            return Some(e.clone());
        }
        // A pure string constant parses to a known element count of pure
        // strings — `lappend` on `{a b}` starts from two `String` elements.
        let rules = tcl_syntax::word_rules::WordValueRules::of_profile(ctx.registry.profile());
        if t.tcl_type() == Some(TclType::String)
            && let Some(LatticeValue::Const(ConstValue::String(text))) = ctx.const_of(target)
            && let Ok(parsed) = rules.split_list(text)
        {
            if parsed.len() > MAX_EXACT_ELEMENTS {
                return Some(Elements::Uniform(Box::new(TypeShape::String)));
            }
            return Some(Elements::Exact(
                parsed.iter().map(|_| Some(TypeShape::String)).collect(),
            ));
        }
    }
    None
}

/// Append `value_words` as new elements after `prior`, keeping `Exact`
/// arity when both sides pin one (the phi joins collapse mismatched
/// loop-carried arities — see [`join_elements`] — so the fixpoint
/// terminates).
fn append_list_elements<S: std::hash::BuildHasher>(
    ctx: &WordTypingCtx<'_, S>,
    prior: Option<Elements>,
    value_words: &[&str],
) -> Elements {
    let appended = build_exact_elements(ctx, value_words);
    match (prior, appended) {
        (None, appended) => appended,
        (Some(Elements::Exact(existing)), Elements::Exact(new)) => {
            let mut merged = existing.into_vec();
            merged.extend(new.into_vec());
            if merged.len() > MAX_EXACT_ELEMENTS {
                let shapes: Vec<TypeShape> = merged.into_iter().flatten().collect();
                return uniform_bound_of_shapes(&shapes);
            }
            Elements::Exact(merged.into_boxed_slice())
        }
        (Some(prior), appended) => {
            // No exact arity on one side: fall back to the joint uniform
            // bound when both sides admit one.
            match (prior.uniform_shape(), appended.uniform_shape()) {
                (Some(a), Some(b)) => match shape_join(&a, &b) {
                    Some(joined) => Elements::Uniform(Box::new(joined)),
                    None => Elements::Unknown,
                },
                _ => Elements::Unknown,
            }
        }
    }
}

/// The uniform bound over a shape list, or no facts when empty / unjoinable.
fn uniform_bound_of_shapes(shapes: &[TypeShape]) -> Elements {
    let mut acc: Option<TypeShape> = None;
    for shape in shapes {
        acc = Some(match acc {
            None => shape.clone(),
            Some(prev) => match shape_join(&prev, shape) {
                Some(joined) => joined,
                None => return Elements::Unknown,
            },
        });
    }
    match acc {
        Some(shape) => Elements::Uniform(Box::new(shape)),
        None => Elements::Unknown,
    }
}

/// Infer the intrep a `set`-style value *word* stores.
///
/// The shared body of the [`Statement::AssignValue`] typing and the
/// value-passthrough typing of a canonically-`set` [`Statement::Call`] (an
/// aliased or renamed `set`).  A pure `$var` reference inherits the source
/// version's type, a `[cmd …]` command substitution takes the command's
/// declared return type (or an object-collection retrieval), an
/// interpolated / otherwise-complex word is `String`, and a bare literal is
/// classified by its Tcl intrep.
fn value_word_type<S: std::hash::BuildHasher>(
    ctx: &WordTypingCtx<'_, S>,
    value: &str,
) -> TypeLattice {
    let stripped = value.trim();
    // Pure variable reference: inherit source type.
    if is_pure_var_ref(stripped, ctx.lexer_config()) {
        let name = normalise_var_name(stripped);
        return lookup_var_type(name, ctx.uses, ctx.types, ctx.ssa)
            .unwrap_or_else(TypeLattice::unknown);
    }
    // Command substitution: [cmd ...].
    if stripped.starts_with('[')
        && stripped.ends_with(']')
        && let Some((cmd, args)) = parse_command_substitution_with_config(
            stripped,
            tcl_lexer::LexerConfig::for_profile(ctx.registry.profile()),
        )
    {
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        // The registry's result↔element fact refines the declared return
        // type: `[list …]` builds per-position elements, `[lindex $l 0]` /
        // `[dict get $d k]` retrieves the container's tracked element shape
        // (subsuming the old object-only collection retrieval — an
        // `Object(class)` element shape IS the `OBJECT(class)` result).
        if let Some(resolved) = tcl_registry::model::resolve_invocation_in_context(
            ctx.registry,
            ctx.context,
            &cmd,
            &arg_refs,
        ) && let Some(fact) = resolved.semantics.return_elements
        {
            // The fact's indices are relative to after the subcommand word
            // when one matched (`dict get $d k` counts from `$d`).
            let elem_args = if resolved.subcommand.is_resolved() {
                arg_refs.get(1..).unwrap_or(&[])
            } else {
                &arg_refs[..]
            };
            if let Some(t) = return_elements_lattice(ctx, fact, elem_args) {
                return t;
            }
            if matches!(fact, ReturnElements::ElementOf { .. }) {
                return TypeLattice::overdefined();
            }
        }
        if let Some(copied) = copied_object_type(ctx, &cmd, &arg_refs) {
            return copied;
        }
        return return_type_for_command(
            ctx.registry,
            &cmd,
            &arg_refs,
            ctx.known_classes,
            ctx.namespace,
        );
    }
    // String interpolation or complex value.
    if value.contains('$') || value.contains('[') {
        return TypeLattice::of(TclType::String);
    }
    literal_type(value, ctx.numbers)
}

/// The type of a `[cmd $src …]` whose registry state transitions declare an
/// object copy (`oo::copy`): the copy is an instance of the source's class,
/// so a source variable typed `OBJECT(class)` types the result the same way
/// (#2609).
fn copied_object_type<S: std::hash::BuildHasher>(
    ctx: &WordTypingCtx<'_, S>,
    cmd: &str,
    args: &[&str],
) -> Option<TypeLattice> {
    let index = copy_source_index(ctx.registry, ctx.context, cmd, args)?;
    let name = normalise_var_name(args.get(index)?);
    let t = lookup_var_type(name, ctx.uses, ctx.types, ctx.ssa)?;
    (t.kind() == TypeKind::Known
        && matches!(t.tcl_type(), Some(TclType::Object))
        && t.class_name().is_some())
    .then_some(t)
}

/// The index in `args` of the source object of `cmd args…` when the
/// registry's state transitions declare the call an object copy
/// (`oo::copy $src ?dst?`) and the source word is a pure `$var`. The source
/// word is passed to the resolution as a substituted word, so the
/// transition names its argument index rather than a spelling.
pub(crate) fn copy_source_index(
    registry: &CommandRegistry,
    context: Option<&tcl_registry::model::ResolvedContext>,
    cmd: &str,
    args: &[&str],
) -> Option<usize> {
    use tcl_registry::InvocationWord;
    use tcl_registry::state_transition::{
        ObjectDispatchTransition, StateTransition, TransitionSubject,
    };
    let config = tcl_lexer::LexerConfig::for_profile(registry.profile());
    let words: Vec<InvocationWord<'_>> = args
        .iter()
        .map(|a| {
            if is_pure_var_ref(a, config) {
                InvocationWord::Dynamic
            } else if a.contains(['$', '[']) || a.starts_with("{*}") {
                InvocationWord::Opaque
            } else {
                InvocationWord::Literal(a)
            }
        })
        .collect();
    let resolved = tcl_registry::model::resolve_invocation_words_in_context(
        registry,
        context,
        tcl_registry::InvocationWords::structured(InvocationWord::Literal(cmd), &words),
    )?;
    resolved
        .state_transitions()
        .facts()
        .iter()
        .find_map(|fact| match &fact.transition {
            StateTransition::ObjectDispatch(ObjectDispatchTransition::Copy {
                source: TransitionSubject::Unknown { argument_index, .. },
                ..
            }) => Some(*argument_index),
            _ => None,
        })
        .filter(|index| args.get(*index).is_some_and(|a| is_pure_var_ref(a, config)))
}

/// Read an empty class declaration through registry manufacturer descriptors.
fn empty_source_class(
    command: &str,
    args: &[String],
    tokens: &crate::ir::CommandTokens,
    registry: &CommandRegistry,
) -> Option<String> {
    let spec = registry.get(command)?;
    if !spec.traits.contains(tcl_registry::Traits::IS_OO_METACLASS)
        || spec.definition_body?.family != tcl_registry::definer::DefinerFamily::TclOo
    {
        return None;
    }
    let method = spec
        .manufacturer_methods
        .iter()
        .find(|method| args.first().is_some_and(|arg| arg == method.keyword))?;
    let body_index = usize::from(method.definition_body_at?);
    let name_index = usize::from(method.names_instance_at?);
    let words = tokens.words();
    let class =
        crate::registry_invocation::invocation_word(words.get(name_index + 1)?).literal()?;
    let body = crate::registry_invocation::invocation_word(words.get(body_index + 1)?).literal()?;
    (body.trim().is_empty() && args.len() == body_index + 1)
        .then(|| crate::naming::normalise_qualified_name(class))
}

fn caller_safe_factory_invocation(
    registry: &CommandRegistry,
    head: &str,
    args: &[&str],
    classes: &HashSet<String>,
) -> bool {
    let grammar = &tcl_registry::definer::TCLOO_GRAMMAR;
    if classes.contains(&crate::naming::normalise_qualified_name(head)) {
        return args
            .first()
            .and_then(|word| grammar.manufacturer(word))
            .is_some_and(|method| {
                method.names_instance_at.is_none()
                    && method.visibility == tcl_registry::definer::MemberVisibility::Exported
                    && args.len() == usize::from(method.constructor_args_from)
            });
    }
    let Some(resolved) =
        tcl_registry::model::resolve_invocation_in_context(registry, None, head, args)
    else {
        return false;
    };
    !resolved.semantics.traits.intersects(
        tcl_registry::Traits::EVALUATES_CODE
            | tcl_registry::Traits::CREATES_BARRIER
            | tcl_registry::Traits::CREATES_DYNAMIC_BARRIER,
    ) && !resolved.semantics.state_transitions.is_declared()
}

/// Prove the narrow straight-line case of empty source class factories.
/// Any other opaque invocation, binding transition, class body, or control
/// edge withdraws the proof for the whole function.
fn has_only_caller_safe_factories<S: std::hash::BuildHasher>(
    cfg: &CfgFunction,
    registry: &CommandRegistry,
    known_classes: &HashSet<String, S>,
) -> bool {
    if !cfg.top_level
        || known_classes.is_empty()
        || !cfg.exception_edges.is_empty()
        || cfg.blocks.iter().any(|(id, block)| {
            *id != cfg.entry && (!block.statements.is_empty() || block.terminator.is_some())
        })
        || !matches!(
            cfg.blocks[&cfg.entry].terminator,
            None | Some(Terminator::Goto { .. })
        )
    {
        return false;
    }
    let mut classes = HashSet::new();
    for stmt in &cfg.blocks[&cfg.entry].statements {
        if let Some(marker) = stmt.synthetic_marker() {
            if !matches!(
                marker,
                crate::ir::SyntheticMarker::UnseenCall
                    | crate::ir::SyntheticMarker::GlobalFrameScript
            ) || !cfg.blocks[&cfg.entry]
                .statements
                .iter()
                .any(|host| host.synthetic_marker().is_none() && host.span() == stmt.span())
            {
                return false;
            }
            continue;
        }
        match stmt {
            Statement::Call {
                command,
                args,
                tokens,
                ..
            }
            | Statement::Barrier {
                command,
                args,
                tokens,
                ..
            } => {
                let Some(tokens) = tokens else {
                    return false;
                };
                let words = tokens.words();
                if words
                    .first()
                    .and_then(|word| crate::registry_invocation::invocation_word(word).literal())
                    .is_none()
                {
                    return false;
                }
                let empty_class = empty_source_class(command, args, tokens, registry);
                if let Some(class) = empty_class {
                    if !known_classes.contains(&class) || !classes.insert(class) {
                        return false;
                    }
                    continue;
                }
                if !caller_safe_factory_invocation(
                    registry,
                    command,
                    &args.iter().map(String::as_str).collect::<Vec<_>>(),
                    &classes,
                ) {
                    return false;
                }
            }
            Statement::AssignConst { .. } | Statement::AssignValue { .. } => {}
            _ => return false,
        }
        let embedded = crate::ir_helpers::evaluated_command_substitutions(stmt, registry);
        if embedded.opaque {
            return false;
        }
        for words in embedded.all_commands() {
            let Some(head) = words
                .first()
                .and_then(crate::ir_helpers::CommandWord::literal)
            else {
                return false;
            };
            let args: Vec<_> = words
                .iter()
                .skip(1)
                .map(|word| word.literal().unwrap_or("<dynamic>"))
                .collect();
            if !caller_safe_factory_invocation(registry, head, &args, &classes) {
                return false;
            }
        }
    }
    !classes.is_empty()
}

/// How one statement types the variable(s) it defines.
enum DefTyping {
    /// One lattice applied to every def of the statement.
    Uniform(TypeLattice),
    /// Positional element typing (`lassign`, `foreach` element vars): each
    /// def takes its own lattice; a def absent from the map widens to
    /// `Overdefined`.
    PerDef(HashMap<String, TypeLattice>),
}

/// Infer the type produced by `stmt` under the current `types` map.
#[must_use]
fn evaluate_type_def<S: std::hash::BuildHasher>(
    stmt: &Statement,
    ctx: &WordTypingCtx<'_, S>,
) -> DefTyping {
    match stmt {
        Statement::AssignConst { value, .. } => {
            DefTyping::Uniform(literal_type(value, ctx.numbers))
        }

        Statement::AssignExpr { expr, .. } => {
            // Build a name→TypeLattice map for variables used in the expression.
            let var_types: HashMap<String, TypeLattice> = ctx
                .uses
                .iter()
                .filter_map(|(&sym, &ver)| {
                    let ver = type_version(ctx.ssa, sym, ver, ctx.types);
                    if ver == 0 {
                        return None;
                    }
                    let t = ctx.types.get(&(sym, ver))?;
                    Some((ctx.ssa.var_name(sym).to_owned(), t.clone()))
                })
                .collect();
            DefTyping::Uniform(infer_expr_type(expr, &var_types, 0, ctx.numbers))
        }

        Statement::AssignValue { value, .. } => DefTyping::Uniform(value_word_type(ctx, value)),

        Statement::Incr { .. } => DefTyping::Uniform(TypeLattice::of(TclType::Int)),

        // An expanded call's source words need not match runtime positions.
        Statement::Call {
            command,
            canonical_command,
            args,
            defs,
            foreach_groups,
            tokens,
            ..
        } if !defs.is_empty()
            && !tokens
                .as_ref()
                .is_some_and(crate::ir::CommandTokens::has_argument_expansion) =>
        {
            // Resolve the source spelling through the lowerer's
            // `canonical_command` snapshot (an `interp alias` / `rename`
            // target) so a renamed or aliased builtin — `rename set myset` /
            // `interp alias {} myset {} set` — is typed by the *real* command's
            // registry spec, not left as an unknown `Call` (OVERDEFINED).
            let canon = canonical_command.as_deref().unwrap_or(command);
            let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
            // A canonically-`set` store keeps its runtime `Call` shape for
            // codegen — an aliased / renamed command is not inline-foldable,
            // its binding may change by call time — but for the type lattice
            // its single def takes the *value word's* intrep verbatim, exactly
            // as the un-aliased [`Statement::AssignValue`] path does. Keyed off
            // the canonical command's `Set` lowering hook (the registry's own
            // "this is a value-passthrough store" fact), never the source
            // spelling. The two-arg / single-def guard restricts this to the
            // `set VAR VALUE` setter shape (no `interp alias` prepended args
            // shifting the value word out of `args[1]`, and not the one-arg
            // getter, which has no def).
            if defs.len() == 1
                && arg_refs.len() == 2
                && ctx.registry.get(canon).and_then(|s| s.lowering_hook)
                    == Some(tcl_registry::hooks::LoweringHookId::Set)
            {
                return DefTyping::Uniform(value_word_type(ctx, arg_refs[1]));
            }

            // A destroying command's whole-variable kill (`unset x`) leaves
            // nothing behind to carry a representation: its definition is the
            // lattice's bottom, which a φ joins away, not the command's
            // empty-string result (#2133). An element kill (`unset a(k)`)
            // keeps the typing below — the array's other elements live on.
            if kills_whole_variables(ctx.registry, canon, defs, &arg_refs) {
                return DefTyping::Uniform(TypeLattice::unknown());
            }

            let resolved = tcl_registry::model::resolve_invocation_in_context(
                ctx.registry,
                ctx.context,
                canon,
                &arg_refs,
            );

            // An in-place element write (`lappend VAR v…`, `dict set VAR … v`)
            // evolves the target's container elements — the registry's
            // `VarElementsEffect` fact, generalising the old object-only
            // element-class harvesting to every element shape.
            if let Some(effect) = resolved
                .as_ref()
                .and_then(|resolved| resolved.semantics.var_elements_effect)
            {
                let base = usize::from(
                    resolved
                        .as_ref()
                        .is_some_and(|resolved| resolved.subcommand.is_resolved()),
                );
                if let Some(target) = arg_refs.get(base) {
                    return DefTyping::Uniform(var_elements_effect_lattice(
                        ctx, effect, target, &arg_refs, base,
                    ));
                }
            }

            // How a command types the variable(s) it *writes* is a distinct
            // fact from the value it *returns*.  A destructuring writer
            // (`scan`, `regexp`, `binary scan`) returns a match/convert count
            // while writing element-wise pieces; `gets` returns the character
            // count while writing a text line; `lassign` writes its
            // container's *elements* positionally.  The registry declares this
            // per command / subcommand (`VarWriteTyping`), so the compiler
            // never keys on the command name.  Resolved through `canon`, not
            // the source spelling, so an aliased / renamed destructuring
            // writer (`rename lassign mylassign`) still resolves to the real
            // command's `VarWriteTyping` (FP-SH-15).
            let typing = resolved
                .as_ref()
                .map_or(VarWriteTyping::ReturnValue, |resolved| {
                    resolved.semantics.var_write_typing
                });
            match typing {
                // The default typing stores the command's *return value* in the
                // target — meaningful only for a single-target writer (`append`,
                // `lappend`). A call that writes *several* variables under the
                // default (no override) is not a single-value writer: the
                // synthetic `catch {body} resultVar optionsVar` / `try …` calls
                // carry the body's writes plus the result / options vars as defs
                // while `catch` / `try` return an Int status code, none of which
                // is that status. Broadcasting the return type onto all of them
                // would mistype every such variable, so stay conservative — the
                // old `defs.len() > 1` fallback, now scoped to the default arm
                // rather than a blanket heuristic (a registry `Destructured` /
                // `Fixed` override still applies at any def count).
                VarWriteTyping::ReturnValue if defs.len() > 1 => {
                    DefTyping::Uniform(TypeLattice::overdefined())
                }
                VarWriteTyping::ReturnValue => DefTyping::Uniform(return_type_for_command(
                    ctx.registry,
                    canon,
                    &arg_refs,
                    ctx.known_classes,
                    ctx.namespace,
                )),
                VarWriteTyping::Fixed(t) => DefTyping::Uniform(TypeLattice::of(t)),
                VarWriteTyping::Destructured => DefTyping::Uniform(TypeLattice::overdefined()),
                VarWriteTyping::ElementsOf { container_arg } => elements_of_def_typing(
                    ctx,
                    &arg_refs,
                    defs,
                    foreach_groups.as_deref(),
                    container_arg,
                ),
            }
        }

        // `ExprEval`, `Barrier`, and structured statements that survive as
        // statements (before CFG construction in some paths) all lack a
        // resolvable result type here — treat them conservatively as
        // overdefined.
        _ => DefTyping::Uniform(TypeLattice::overdefined()),
    }
}

/// Whether the call `canon args…` is a destroying command
/// (`Traits::DESTROYS_VARIABLE`, `unset`) naming each of `defs` whole — a
/// word spelling the variable itself, never one of its elements.
fn kills_whole_variables(
    registry: &CommandRegistry,
    canon: &str,
    defs: &[String],
    args: &[&str],
) -> bool {
    registry.get(canon).is_some_and(|spec| {
        spec.traits
            .contains(tcl_registry::Traits::DESTROYS_VARIABLE)
    }) && defs.iter().all(|def| args.contains(&def.as_str()))
}

/// Positional element typing for a [`VarWriteTyping::ElementsOf`] writer.
///
/// Two shapes reach here:
/// - **`lassign $l a b …`** (no `foreach_groups`): target `i` takes element
///   `i` of the container. A tracked `Exact` container types each target
///   from its position — a position past the container's arity is the empty
///   string `lassign` pads with (`String`), an untracked position widens to
///   `Overdefined`.
/// - **`foreach` / `lmap` / `dict for` headers** (`foreach_groups`
///   present): `defs` is the flattened per-group element vars and `args`
///   holds one container word per group. A single-var list group uses the
///   uniform element shape when known and retains unknown positions in a
///   tracked list. Multi-var groups type var `j` from
///   the join of the `Exact` positions congruent to `j` mod the group size, else
///   `Overdefined` (the old multi-def behaviour). A dict group types its
///   value var from the dict's tracked value shape when one exists.
fn elements_of_def_typing<S: std::hash::BuildHasher>(
    ctx: &WordTypingCtx<'_, S>,
    args: &[&str],
    defs: &[String],
    foreach_groups: Option<&[usize]>,
    container_arg: u8,
) -> DefTyping {
    let mut per_def: HashMap<String, TypeLattice> = HashMap::new();

    if let Some(groups) = foreach_groups {
        let mut def_cursor = 0usize;
        for (group, &nvars) in groups.iter().enumerate() {
            let group_defs = defs.get(def_cursor..def_cursor + nvars).unwrap_or(&[]);
            def_cursor += nvars;
            let container_shape = args.get(group).and_then(|w| container_word_shape(ctx, w));
            for (j, def) in group_defs.iter().enumerate() {
                per_def.insert(
                    def.clone(),
                    foreach_var_lattice(container_shape.as_ref(), nvars, j),
                );
            }
        }
        return DefTyping::PerDef(per_def);
    }

    // lassign: targets follow the container word.
    let container = args.get(usize::from(container_arg));
    let elements = container
        .filter(|w| is_pure_var_ref(w, ctx.lexer_config()))
        .and_then(|w| lookup_var_type(normalise_var_name(w), ctx.uses, ctx.types, ctx.ssa))
        .and_then(|t| t.elements().cloned());
    for (i, def) in defs.iter().enumerate() {
        let lattice = match &elements {
            Some(Elements::Exact(shapes)) => {
                if i >= shapes.len() {
                    // Past the container's arity: `lassign` pads with the
                    // empty string.
                    TypeLattice::of(TclType::String)
                } else {
                    shapes[i]
                        .clone()
                        .map_or_else(TypeLattice::overdefined, TypeLattice::of_shape)
                }
            }
            _ => TypeLattice::overdefined(),
        };
        per_def.insert(def.clone(), lattice);
    }
    DefTyping::PerDef(per_def)
}

/// The container shape a `foreach` group's list word denotes, when tracked.
fn container_word_shape<S: std::hash::BuildHasher>(
    ctx: &WordTypingCtx<'_, S>,
    word: &str,
) -> Option<TypeShape> {
    container_word_shape_within(ctx, word, ELEMENT_SOURCE_DEPTH)
}

/// How many element-preserving hops (`lrange` of `lreverse` of a variable
/// joined at a phi …) [`container_word_shape`] follows before it abstains.
const ELEMENT_SOURCE_DEPTH: u8 = 8;

/// [`container_word_shape`] with `budget` element-source hops left.
fn container_word_shape_within<S: std::hash::BuildHasher>(
    ctx: &WordTypingCtx<'_, S>,
    word: &str,
    budget: u8,
) -> Option<TypeShape> {
    let word = word.trim();
    if is_pure_var_ref(word, ctx.lexer_config()) {
        let name = normalise_var_name(word);
        let shape = lookup_var_type(name, ctx.uses, ctx.types, ctx.ssa)
            .and_then(|t| t.single_shape().cloned());
        return match shape {
            None | Some(TypeShape::List(Elements::Unknown)) => ctx
                .ssa
                .var_symbol(name)
                .and_then(|sym| Some((sym, *ctx.uses.get(&sym)?)))
                .and_then(|(sym, version)| {
                    version_element_shape(ctx, sym, version, budget, &mut HashSet::new())
                })
                .map(uniform_list)
                .or(shape),
            known => known,
        };
    }
    if word.starts_with('[') && word.ends_with(']') {
        let value_type = value_word_type(ctx, word);
        return match value_type.single_shape() {
            None | Some(TypeShape::List(Elements::Unknown)) => {
                substitution_element_shape(ctx, word, budget)
                    .map(uniform_list)
                    .or_else(|| value_type.single_shape().cloned())
            }
            Some(shape) => Some(shape.clone()),
        };
    }
    None
}

/// A list every element of which has `element`'s shape.
fn uniform_list(element: TypeShape) -> TypeShape {
    TypeShape::List(Elements::Uniform(Box::new(element)))
}

/// The shape every element of the list `name` holds at `version` — the
/// version's tracked list type, the `[cmd …]` its reaching definition
/// assigned (`set idx [lsearch -all …]` before `foreach i $idx`, #2583), or
/// the join over a phi's incoming versions (`set idx` in both arms of an
/// `if`, #2612). Any version it cannot type, a loop back to a version under
/// way, or an exhausted `budget` abstains.
fn version_element_shape<S: std::hash::BuildHasher>(
    ctx: &WordTypingCtx<'_, S>,
    sym: Symbol,
    version: u32,
    budget: u8,
    under_way: &mut HashSet<ValueKey>,
) -> Option<TypeShape> {
    if version == 0 || budget == 0 || !under_way.insert((sym, version)) {
        return None;
    }
    let result = element_shape_at_definition(ctx, sym, version, budget, under_way);
    under_way.remove(&(sym, version));
    result
}

fn element_shape_at_definition<S: std::hash::BuildHasher>(
    ctx: &WordTypingCtx<'_, S>,
    sym: Symbol,
    version: u32,
    budget: u8,
    under_way: &mut HashSet<ValueKey>,
) -> Option<TypeShape> {
    if let Some(TypeShape::List(elements)) = ctx
        .types
        .get(&(sym, version))
        .and_then(|t| t.single_shape())
        && let Some(element) = elements.uniform_shape()
    {
        return Some(element);
    }
    for block in ctx.ssa.blocks.values() {
        if let Some(phi) = block
            .phis
            .iter()
            .find(|phi| phi.name == sym && phi.version == version)
        {
            let mut joined: Option<TypeShape> = None;
            for &incoming in phi.incoming.values() {
                let shape = version_element_shape(ctx, sym, incoming, budget - 1, under_way)?;
                joined = Some(match joined {
                    None => shape,
                    Some(prev) => shape_join(&prev, &shape)?,
                });
            }
            return joined;
        }
        for st in &block.statements {
            if st.defs.get(&sym) != Some(&version) {
                continue;
            }
            return match &st.statement {
                Statement::AssignValue { value, .. } => {
                    let assignment_ctx = WordTypingCtx {
                        uses: &st.uses,
                        ..*ctx
                    };
                    if is_pure_var_ref(value, ctx.lexer_config()) {
                        let source = ctx.ssa.var_symbol(normalise_var_name(value))?;
                        let version = *st.uses.get(&source)?;
                        version_element_shape(
                            &assignment_ctx,
                            source,
                            version,
                            budget - 1,
                            under_way,
                        )
                    } else if value.starts_with('[') && value.ends_with(']') {
                        substitution_element_shape(&assignment_ctx, value, budget - 1)
                    } else {
                        None
                    }
                }
                _ => None,
            };
        }
    }
    None
}

/// The shape every element of the list `[cmd …]` holds, for a container
/// whose result is not a guaranteed list (`lsearch -all`): an empty result
/// iterates nothing, so only the elements' own type reaches the loop.
///
/// The registry says where the elements come from
/// ([`tcl_registry::CommandSpec::return_elements_for_call`]): a fixed type, the
/// elements of a list argument (`lrange`, `lreverse`, a plain `lsort`, which
/// share the source's element objects and so keep their intrep), or the
/// result of a script argument (`lmap`'s body).
fn substitution_element_shape<S: std::hash::BuildHasher>(
    ctx: &WordTypingCtx<'_, S>,
    word: &str,
    budget: u8,
) -> Option<TypeShape> {
    let (cmd, args) = parse_command_substitution_with_config(
        word,
        tcl_lexer::LexerConfig::for_profile(ctx.registry.profile()),
    )?;
    call_element_shape(ctx, &cmd, &args, budget)
}

fn call_element_shape<S: std::hash::BuildHasher>(
    ctx: &WordTypingCtx<'_, S>,
    cmd: &str,
    args: &[String],
    budget: u8,
) -> Option<TypeShape> {
    use tcl_registry::return_type::CallElements;
    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let Some(spec) = ctx.registry.get(cmd) else {
        return procedure_element_shape(ctx, cmd);
    };
    match spec.return_elements_for_call(&arg_refs)? {
        CallElements::Typed(element) => Some(TypeShape::from_coarse(element)),
        CallElements::SameAsArg(index) => {
            let source = arg_refs.get(index)?;
            match container_word_shape_within(ctx, source, budget.checked_sub(1)?)? {
                TypeShape::List(elements) => elements.uniform_shape(),
                _ => None,
            }
        }
        CallElements::ScriptResults(index) => script_result_shape(ctx, arg_refs.get(index)?),
    }
}

/// The shape every element of the list a call to the module's procedure
/// `head` returns holds ([`return_element_summary`]), where its binding
/// stands. Asking marks the run as reading the module, held or not.
fn procedure_element_shape<S: std::hash::BuildHasher>(
    ctx: &WordTypingCtx<'_, S>,
    head: &str,
) -> Option<TypeShape> {
    ctx.module.asked.set(true);
    ctx.module
        .procedures?
        .return_elements(head, ctx.module.function)
        .map(TypeShape::from_coarse)
}

/// The element intrep shared by every reachable result of a trusted procedure.
pub(crate) fn return_element_summary(
    (cfg, ssa): (&CfgFunction, &SsaFunction),
    body: &crate::ir::Script,
    registry: &CommandRegistry,
    trace: crate::compilation_unit::ModuleTraceFacts<'_>,
    config: tcl_lexer::LexerConfig,
) -> Option<TclType> {
    if !has_simple_result_paths(body, registry)
        || trace.has_dynamic_variable_trace
        || trace.deferred_writes.any
        || !trace.traced_variables.is_empty()
        || !trace.deferred_writes.names.is_empty()
    {
        return None;
    }
    let dynamic = crate::dynamic_names::dynamic_name_barrier(cfg, registry, config);
    if dynamic.writes
        || dynamic.destroys
        || !crate::var_observability::analyse_var_observability(cfg, ssa, registry)
            .escaping_var_names()
            .is_empty()
    {
        return None;
    }
    let sccp = crate::sccp::sccp(
        cfg,
        ssa,
        None,
        crate::tcl_expr_eval::FoldPolicy::from_registry(registry),
        crate::sccp::TraceInputs {
            registry,
            traced_variables: trace.traced_variables,
            has_dynamic_variable_trace: false,
            deferred_writes: trace.deferred_writes,
            analysis_context: None,
            existence: None,
        },
    );
    let known_classes = HashSet::new();
    let types = propagate_types(
        cfg,
        ssa,
        &sccp,
        registry,
        &known_classes,
        &known_classes,
        trace,
    );
    let asked = std::cell::Cell::new(false);
    let namespace = function_namespace(&cfg.name);
    let generation = registry
        .profile()
        .map(crate::environment_ingress::context_for_profile);
    let mut summary = None;
    for &id in &sccp.executable_blocks {
        let block = cfg.blocks.get(&id)?;
        let ctx = WordTypingCtx {
            uses: &ssa.blocks.get(&id)?.exit_versions,
            context: generation
                .as_deref()
                .map(tcl_registry::model::ContextRegistry::context),
            types: &types,
            values: &sccp.values,
            registry,
            known_classes: &known_classes,
            namespace: &namespace,
            ssa,
            numbers: numbers_of(registry),
            module: ModuleTyping {
                procedures: None,
                function: &cfg.name,
                asked: &asked,
            },
        };
        let next = match &block.terminator {
            Some(Terminator::Return {
                value: Some(word),
                braced: false,
                ..
            }) => result_word_elements(&ctx, word)?,
            Some(Terminator::Return {
                value: None,
                expr: None,
                ..
            }) => continue,
            Some(Terminator::Return { .. }) => return None,
            Some(_) => continue,
            None => fallthrough_elements(&ctx, fallthrough_command(cfg, &sccp, id, body)?)?,
        };
        summary = Some(match summary {
            None => next,
            Some(previous) => shape_join(&previous, &next)?,
        });
    }
    summary.map(|shape| shape.coarse())
}

fn fallthrough_command<'a>(
    cfg: &CfgFunction,
    sccp: &SccpResult,
    exit: BlockId,
    body: &'a crate::ir::Script,
) -> Option<&'a Statement> {
    // The CFG inserts an empty exit after the final Tcl command. A last
    // statement from inside a compound command does not own its result.
    let last = body.statements.last()?;
    let mut tails = sccp.executable_edges.iter().filter(|(_, to)| *to == exit);
    let (tail, _) = tails.next()?;
    let statement = cfg.blocks.get(tail)?.statements.last()?;
    (tails.next().is_none() && statement.span() == last.span()).then_some(last)
}

/// Option-bearing returns and exception handlers may make a different value
/// leave the procedure from the one in the CFG's return terminator.
fn has_simple_result_paths(body: &crate::ir::Script, registry: &CommandRegistry) -> bool {
    use tcl_registry::hooks::LoweringHookId;
    let mut simple = true;
    crate::ir::for_each_statement(body, &mut |statement| {
        simple &= match statement {
            Statement::Catch { .. } | Statement::Try { .. } | Statement::Barrier { .. } => false,
            Statement::AssignValue { value, .. } => value.trim() == value,
            Statement::Call {
                command,
                canonical_command,
                ..
            } => !registry
                .get(canonical_command.as_deref().unwrap_or(command))
                .is_some_and(|spec| {
                    matches!(
                        spec.lowering_hook,
                        Some(LoweringHookId::Return | LoweringHookId::Catch | LoweringHookId::Try)
                    ) || spec
                        .traits
                        .contains(tcl_registry::Traits::TRANSFERS_CONTROL)
                }),
            _ => true,
        };
    });
    simple
}

fn result_word_elements<S: std::hash::BuildHasher>(
    ctx: &WordTypingCtx<'_, S>,
    word: &str,
) -> Option<TypeShape> {
    // Padding a substitution concatenates a string, losing the intrep of
    // its elements even though the list still has the same contents.
    if word.trim() != word {
        return None;
    }
    match container_word_shape(ctx, word)? {
        TypeShape::List(elements) => elements.uniform_shape(),
        _ => None,
    }
}

/// Read the last Tcl command's result at the empty CFG exit that follows
/// the procedure's normal fall-through.
fn fallthrough_elements<S: std::hash::BuildHasher>(
    ctx: &WordTypingCtx<'_, S>,
    last: &Statement,
) -> Option<TypeShape> {
    match last {
        Statement::Call {
            command,
            canonical_command,
            args,
            tokens,
            ..
        } => {
            if tokens.as_ref().is_some_and(|tokens| {
                tokens
                    .word_exprs
                    .iter()
                    .any(|word| matches!(word, crate::ir::WordExpr::Expand { .. }))
            }) {
                return None;
            }
            let head = canonical_command.as_deref().unwrap_or(command);
            if let [name] = args.as_slice()
                && ctx.registry.get(head)?.lowering_hook
                    == Some(tcl_registry::hooks::LoweringHookId::Set)
                && crate::value_shapes::is_static_var_word(name)
            {
                return exit_variable_elements(ctx, name);
            }
            call_element_shape(ctx, head, args, ELEMENT_SOURCE_DEPTH)
        }
        Statement::AssignValue { name, .. } => exit_variable_elements(ctx, name),
        _ => None,
    }
}

fn exit_variable_elements<S: std::hash::BuildHasher>(
    ctx: &WordTypingCtx<'_, S>,
    name: &str,
) -> Option<TypeShape> {
    let sym = ctx.ssa.var_symbol(name)?;
    version_element_shape(
        ctx,
        sym,
        *ctx.uses.get(&sym)?,
        ELEMENT_SOURCE_DEPTH,
        &mut HashSet::new(),
    )
}

/// The shape a script word's result always has, for a body that is one
/// single-argument `expr` (`lmap j $l {expr {$j + 1}}`): the expression's
/// operator decides its type whatever its operands hold. Any other body
/// abstains.
fn script_result_shape<S: std::hash::BuildHasher>(
    ctx: &WordTypingCtx<'_, S>,
    script: &str,
) -> Option<TypeShape> {
    let script = script.trim();
    let body = script
        .strip_prefix('{')
        .and_then(|inner| inner.strip_suffix('}'))
        .unwrap_or(script);
    let (_, _, expression, _) = crate::lowering_hooks::extract_single_expr_arg_with_config(
        body,
        &crate::alias::CommandAliasMap::default(),
        ctx.namespace,
        ctx.registry,
        ctx.context,
        tcl_lexer::LexerConfig::for_profile(ctx.registry.profile()),
    )?;
    let node = crate::parse_expr_for_profile(&expression, ctx.registry.profile());
    infer_expr_type(&node, &HashMap::new(), 0, ctx.numbers)
        .single_shape()
        .filter(|shape| shape.is_numeric_family())
        .cloned()
}

/// The lattice for one `foreach` element variable — var `j` of an
/// `nvars`-wide group iterating `container_shape`.
fn foreach_var_lattice(container_shape: Option<&TypeShape>, nvars: usize, j: usize) -> TypeLattice {
    match container_shape {
        Some(TypeShape::List(elements)) => {
            if nvars == 1 {
                match elements.uniform_shape() {
                    Some(shape) => TypeLattice::of_shape(shape),
                    // A fixed-arity list can hold shared argument objects
                    // whose representation is unknown (#2504).
                    None if matches!(elements, Elements::Exact(_)) => TypeLattice::overdefined(),
                    None => TypeLattice::of(TclType::String),
                }
            } else if let Elements::Exact(shapes) = elements {
                // Var `j` sees positions j, j+nvars, j+2·nvars, …
                let mut acc: Option<TypeShape> = None;
                for shape in shapes.iter().skip(j).step_by(nvars) {
                    let Some(shape) = shape else {
                        return TypeLattice::overdefined();
                    };
                    acc = Some(match acc {
                        None => shape.clone(),
                        Some(prev) => match shape_join(&prev, shape) {
                            Some(joined) => joined,
                            None => return TypeLattice::overdefined(),
                        },
                    });
                }
                acc.map_or_else(
                    // No positions at this stride: the var gets the empty
                    // string `foreach` pads with.
                    || TypeLattice::of(TclType::String),
                    TypeLattice::of_shape,
                )
            } else {
                TypeLattice::overdefined()
            }
        }
        // A dict group (`dict for {k v} $d`): the key stringifies, the value
        // takes the dict's tracked value shape. Without a tracked value
        // shape both stay conservative (the old multi-def behaviour).
        Some(TypeShape::Dict(elements)) => {
            if nvars == 2 && j == 1 {
                elements
                    .uniform_shape()
                    .map_or_else(TypeLattice::overdefined, TypeLattice::of_shape)
            } else if nvars == 2 && j == 0 && elements.uniform_shape().is_some() {
                TypeLattice::of(TclType::String)
            } else {
                TypeLattice::overdefined()
            }
        }
        // The untracked-list heuristic is shared with the existing
        // shimmer checks. An Exact list above carries per-position facts.
        _ if nvars == 1 => TypeLattice::of(TclType::String),
        _ => TypeLattice::overdefined(),
    }
}

/// The types the fresh versions a call to code the module cannot see gives the
/// names live after it start with, in the blocks that run: overdefined, since
/// that code may rebind each — unless the function is
/// the narrow straight-line case whose factories no handler can reach
/// ([`has_only_caller_safe_factories`]), where they keep the lineage's types.
fn registry_clobber_types<S: std::hash::BuildHasher>(
    cfg: &CfgFunction,
    ssa: &SsaFunction,
    sccp: &SccpResult,
    registry: &CommandRegistry,
    known_classes: &HashSet<String, S>,
) -> HashMap<ValueKey, TypeLattice> {
    let mut types = HashMap::new();
    if has_only_caller_safe_factories(cfg, registry, known_classes) {
        return types;
    }
    for (block, markers) in &ssa.value_clobbers {
        if sccp.executable_blocks.contains(block) {
            for versions in markers.values() {
                for (&symbol, &(_, fresh)) in versions {
                    types.insert((symbol, fresh), TypeLattice::overdefined());
                }
            }
        }
    }
    types
}

/// Run type propagation over one SSA function.
///
/// Returns a map from `(variable_name, ssa_version)` to inferred
/// `TypeLattice`. Values absent from the map are implicitly `Unknown`.
///
/// Every def of a name [`crate::sccp::is_externally_mutable`] considers
/// externally mutable — fully namespace-qualified, aliased via `global`/
/// `variable`/`upvar`/traced *within this function* ([`crate::var_observability::
/// analyse_var_observability`]), named by `extra_global_escaping` (the
/// whole-module `global`-declaration scan for the *top-level* unit — see
/// [`crate::var_observability::scan_module_global_names`]), or traced
/// *anywhere in the module* (`trace_facts`), or written by a callback script
/// of the module — is forced `Overdefined` here,
/// reusing the exact predicate [`crate::sccp::sccp_with_extra_escaping`] and
/// [`crate::optimiser::propagation`]'s O102 load-forwarding already apply to
/// their own (separate) lattices, rather than re-deriving a third,
/// potentially-divergent notion of "externally mutable" for this one. A
/// `set`-only view of such a name's literal types is not sound: a callee's
/// `global NAME; set NAME …`, a top-level name no procedure declares
/// `global` itself but another's `global NAME` can still reach, or a write
/// trace's callback, can all change what the name actually holds — reporting
/// a shimmer purely from the visible literals could be a false positive (or
/// miss the real one). `extra_global_escaping` is empty and `trace_facts` is
/// [`crate::compilation_unit::ModuleTraceFacts::none()`] for the
/// module-context-free callers ([`Self`] unit tests, isolated single-function
/// rebuilds with no module to scan).
#[must_use]
pub fn propagate_types<S: std::hash::BuildHasher>(
    cfg: &CfgFunction,
    ssa: &SsaFunction,
    sccp: &SccpResult,
    registry: &CommandRegistry,
    known_classes: &HashSet<String, S>,
    extra_global_escaping: &HashSet<String, S>,
    trace_facts: crate::compilation_unit::ModuleTraceFacts<'_>,
) -> HashMap<ValueKey, TypeLattice> {
    propagate_types_in_module(
        (cfg, ssa, sccp),
        registry,
        known_classes,
        extra_global_escaping,
        trace_facts,
        None,
    )
    .0
}

/// [`propagate_types`] reading the module's `procedures` where the caller
/// holds them — the element type a call to one of them returns (#2612).
/// The flag says whether the run asked for them, held or not: a run that
/// asked without them answers less than one with them.
pub(crate) fn propagate_types_in_module<S: std::hash::BuildHasher>(
    (cfg, ssa, sccp): (&CfgFunction, &SsaFunction, &SccpResult),
    registry: &CommandRegistry,
    known_classes: &HashSet<String, S>,
    extra_global_escaping: &HashSet<String, S>,
    trace_facts: crate::compilation_unit::ModuleTraceFacts<'_>,
    procedures: Option<&crate::interprocedural::ModuleProcedures<'_>>,
) -> (HashMap<ValueKey, TypeLattice>, bool) {
    let asked = std::cell::Cell::new(false);
    let preds = cfg.predecessors();
    let order = crate::sccp::cfg_order(cfg);
    let mut escaping = crate::var_observability::analyse_var_observability(cfg, ssa, registry)
        .escaping_var_names();
    if !extra_global_escaping.is_empty() {
        escaping.extend(extra_global_escaping.iter().cloned());
    }
    escaping.extend(trace_facts.traced_variables.iter().cloned());
    escaping.extend(trace_facts.deferred_writes.names.iter().cloned());
    // Constructor heads written `[Foo new]` inside this function resolve
    // relative names against the function's own namespace.
    let namespace = function_namespace(&cfg.name);
    // The I4 binding proof for spec-fact specialisation: the dialect-
    // selected registry's own environment context (a profile-less
    // registry carries no obligation).
    let generation = registry
        .profile()
        .map(crate::environment_ingress::context_for_profile);
    let entering = versions_entering_foreach(ssa);
    let ctx = StatementTypingCtx {
        ssa,
        entering: &entering,
        context: generation
            .as_deref()
            .map(tcl_registry::model::ContextRegistry::context),
        registry,
        known_classes,
        namespace: &namespace,
        values: &sccp.values,
        folded: &sccp.folded_types,
        escaping: &escaping,
        has_dynamic_variable_trace: trace_facts.has_dynamic_variable_trace
            || trace_facts.deferred_writes.any,
        numbers: numbers_of(registry),
        module: ModuleTyping {
            procedures,
            function: &cfg.name,
            asked: &asked,
        },
    };

    let mut types = registry_clobber_types(cfg, ssa, sccp, registry, known_classes);
    let mut changed = true;
    while changed {
        changed = false;
        for bn in &order {
            if !sccp.executable_blocks.contains(bn) {
                continue;
            }
            let Some(ssa_block) = ssa.blocks.get(bn) else {
                continue;
            };

            // Phi nodes at non-entry blocks.
            if *bn != cfg.entry {
                let mut exec_preds: Vec<BlockId> = preds.get(bn).map_or_default(|ps| {
                    ps.iter()
                        .filter(|p| sccp.executable_edges.contains(&(**p, *bn)))
                        .copied()
                        .collect()
                });
                // `predecessors()` yields a `HashSet`, so the fold order below is
                // nondeterministic — and `type_join` is *not* order-independent
                // for a 3+-way shimmer merge (it records only a `(from, to)`
                // pair), so an unsorted fold makes the S101 message name
                // different types run-to-run.  Sort for a stable join order.
                exec_preds.sort_unstable();

                for phi in &ssa_block.phis {
                    if exec_preds.is_empty() {
                        continue;
                    }
                    let mut phi_type = TypeLattice::unknown();
                    for pred in &exec_preds {
                        let ver = type_version(
                            ssa,
                            phi.name,
                            phi.incoming.get(pred).copied().unwrap_or(0),
                            &types,
                        );
                        // A version-0 incoming is the entry / live-in root (a
                        // proc parameter, global, or other caller-supplied
                        // value). Its runtime type is unknown at compile time,
                        // so it joins in as OVERDEFINED — never skipped.
                        // Skipping it would let a phi that merges a live-in
                        // with a defined-arm type collapse to that arm's type,
                        // so a conditionally-assigned parameter
                        // (`proc p {c x} { if {$c} { set x 5 } … $x }`) would
                        // be typed solely from the assigned arm and the S101 /
                        // W307 / W308 consumers would report facts false for
                        // the not-taken path. Mirrors `sccp_process_phis`.
                        let t = if ver == 0 {
                            TypeLattice::overdefined()
                        } else {
                            types
                                .get(&(phi.name, ver))
                                .cloned()
                                .unwrap_or_else(TypeLattice::unknown)
                        };
                        phi_type = type_join(&phi_type, &t);
                    }
                    let key = (phi.name, phi.version);
                    let old = types
                        .get(&key)
                        .cloned()
                        .unwrap_or_else(TypeLattice::unknown);
                    let merged = type_join(&old, &phi_type);
                    if merged != old {
                        types.insert(key, merged);
                        changed = true;
                    }
                }
            }

            // Statements, under the type refinements in force at the block.
            if type_refined_statements(&mut types, (sccp, *bn), ssa_block, &ctx) {
                changed = true;
            }
        }
    }

    (types, asked.get())
}

/// Type one block's statements under the type refinements in force there
/// ([`types_at`]): a version a `string is` test or a numeric `==` proved a
/// type of reads as that type in the block, and as its own past it. Whether
/// a type moved.
fn type_refined_statements<S: std::hash::BuildHasher>(
    types: &mut HashMap<ValueKey, TypeLattice>,
    (sccp, block): (&SccpResult, BlockId),
    ssa_block: &crate::ssa::SsaBlock,
    ctx: &StatementTypingCtx<'_, S>,
) -> bool {
    let narrowed: Vec<(ValueKey, Option<TypeLattice>)> = types_at(types, sccp, block)
        .into_iter()
        .map(|(key, ty)| (key, types.insert(key, ty)))
        .collect();
    let changed = type_infer_process_statements(types, ssa_block, ctx);
    for (key, before) in narrowed {
        match before {
            Some(ty) => {
                types.insert(key, ty);
            }
            None => {
                types.remove(&key);
            }
        }
    }
    changed
}

/// The type each version a type refinement in force at `block` names holds
/// there ([`SccpResult::refinements_in`]): the type the test proved, or the
/// version's own where that is the proved one or narrower
/// ([`refined_type`]), the refinements of one version applied in turn. The
/// test's own conversion is why a type holds: `string is integer -strict
/// $x` and `$x == 1` leave `x` with a numeric representation whatever it
/// had.
fn types_at(
    types: &HashMap<ValueKey, TypeLattice>,
    sccp: &SccpResult,
    block: BlockId,
) -> HashMap<ValueKey, TypeLattice> {
    let mut narrowed: HashMap<ValueKey, TypeLattice> = HashMap::new();
    for refinement in sccp.refinements_in(block) {
        let tcl_registry::value_transfer::FactView::Domain(
            tcl_registry::value_transfer::DomainFact::Type {
                intrep: Some(proved),
                ..
            },
        ) = &refinement.fact
        else {
            continue;
        };
        // A version-0 key is what the frame entered with, a parameter's
        // argument among them, which no definition types: the live-in
        // root, as a φ reads it.
        let own = narrowed
            .get(&refinement.key)
            .or_else(|| types.get(&refinement.key))
            .cloned()
            .unwrap_or_else(|| {
                if refinement.key.1 == 0 {
                    TypeLattice::overdefined()
                } else {
                    TypeLattice::unknown()
                }
            });
        let refined = refined_type(&own, *proved);
        if refined != own {
            narrowed.insert(refinement.key, refined);
        }
    }
    narrowed
}

/// Per block, the type each version a type refinement in force there names
/// holds there ([`types_at`]), over the function's settled `types`: what a
/// use in the block reads, where it differs from the version's own type.
#[must_use]
pub(crate) fn types_in_force(
    types: &HashMap<ValueKey, TypeLattice>,
    sccp: &SccpResult,
) -> HashMap<(BlockId, ValueKey), TypeLattice> {
    sccp.refinements_at
        .keys()
        .flat_map(|&block| {
            types_at(types, sccp, block)
                .into_iter()
                .map(move |(key, ty)| ((block, key), ty))
        })
        .collect()
}

/// What a version typed `own` is typed where a refinement proved `proved`:
/// its own type where that is the proved one or narrower (an integer where
/// a number is proved), the proved type otherwise, and the optimistic
/// bottom for a version not typed yet.
fn refined_type(own: &TypeLattice, proved: TclType) -> TypeLattice {
    let within = |ty: TclType| {
        ty == proved || (proved == TclType::Numeric && matches!(ty, TclType::Int | TclType::Double))
    };
    match own.kind() {
        TypeKind::Unknown => own.clone(),
        TypeKind::Known if own.tcl_type().is_some_and(within) => own.clone(),
        _ => TypeLattice::of(proved),
    }
}

/// Shared, read-only context for [`type_infer_process_statements`].
struct StatementTypingCtx<'a, S: std::hash::BuildHasher> {
    ssa: &'a SsaFunction,
    /// See [`versions_entering_foreach`].
    entering: &'a HashMap<ValueKey, u32>,
    /// See [`WordTypingCtx::context`].
    context: Option<&'a tcl_registry::model::ResolvedContext>,
    registry: &'a CommandRegistry,
    known_classes: &'a HashSet<String, S>,
    namespace: &'a str,
    /// SCCP constants — purity evidence and constant list/index values for
    /// the element-inference helpers (see [`WordTypingCtx::values`]).
    values: &'a HashMap<ValueKey, LatticeValue>,
    /// The folded types SCCP's evaluations state
    /// ([`crate::sccp::SccpResult::folded_types`]): a definition the static
    /// typing leaves unknown takes the type its evaluation proved.
    folded: &'a HashMap<ValueKey, crate::value_transfer::FoldedType>,
    /// Names [`crate::sccp::is_externally_mutable`] should treat as
    /// unconditionally aliased/escaping (per-function `analyse_var_observability`
    /// union'd with the caller's whole-module `extra_global_escaping` and
    /// `trace_facts.traced_variables`).
    escaping: &'a HashSet<String>,
    has_dynamic_variable_trace: bool,
    /// The target release's numeric-literal grammar — see [`numbers_of`].
    numbers: NumberSyntax,
    /// See [`WordTypingCtx::module`].
    module: ModuleTyping<'a>,
}

/// The version each phi of a `foreach` header joins with the loop's own.
///
/// The header's list words are evaluated once, before the first iteration,
/// but its block is also the back edge's target, so a variable the body may
/// write reaches them as a phi. They read the phi's operand from outside the
/// loop, not the join.
fn versions_entering_foreach(ssa: &SsaFunction) -> HashMap<ValueKey, u32> {
    let mut entering = HashMap::new();
    let mut dominators = None;
    for (&header, block) in &ssa.blocks {
        let is_header =
            |stmt: &crate::ssa::SsaStatement| crate::ssa::is_foreach_header(&stmt.statement);
        if block.phis.is_empty() || !block.statements.iter().any(is_header) {
            continue;
        }
        let dominators = dominators.get_or_insert_with(|| ssa.dominator_intervals());
        for phi in &block.phis {
            let mut outside = phi
                .incoming
                .iter()
                .filter(|(pred, _)| !dominators.dominates(header, **pred))
                .map(|(_, &version)| version);
            if let Some(first) = outside.next()
                && outside.all(|version| version == first)
            {
                entering.insert((phi.name, phi.version), first);
            }
        }
    }
    entering
}

/// The versions `stmt` reads: its `uses`, or what entered the loop where it
/// is a `foreach` header ([`versions_entering_foreach`]).
fn versions_read<'a>(
    stmt: &'a crate::ssa::SsaStatement,
    entering: &HashMap<ValueKey, u32>,
) -> std::borrow::Cow<'a, HashMap<Symbol, u32>> {
    if entering.is_empty() || !crate::ssa::is_foreach_header(&stmt.statement) {
        return std::borrow::Cow::Borrowed(&stmt.uses);
    }
    let read = |(&symbol, &version)| {
        let version = entering.get(&(symbol, version)).copied().unwrap_or(version);
        (symbol, version)
    };
    std::borrow::Cow::Owned(stmt.uses.iter().map(read).collect())
}

/// Evaluate each statement's defs for one block, forcing every def of a name
/// [`crate::sccp::is_externally_mutable`] considers externally mutable to
/// `Overdefined` regardless of what its own literal/expression would
/// otherwise infer. Returns `true` if any lattice value changed. Extracted
/// from [`propagate_types`], mirroring [`crate::sccp::sccp_process_statements`]'s
/// shape for the (separate) constant-folding lattice.
fn type_infer_process_statements<S: std::hash::BuildHasher>(
    types: &mut HashMap<ValueKey, TypeLattice>,
    ssa_block: &crate::ssa::SsaBlock,
    ctx: &StatementTypingCtx<'_, S>,
) -> bool {
    let mut changed = false;
    for ssa_stmt in &ssa_block.statements {
        let stmt = &ssa_stmt.statement;
        // A barrier widens every def to OVERDEFINED (it may have mutated
        // them arbitrarily); a scope-alias declaration (`global`/`variable`/
        // `upvar`/`namespace upvar`) likewise widens its defs — the
        // imported variable's intrep is external and unknown.
        let inferred = match stmt {
            Statement::Barrier { .. } => DefTyping::Uniform(TypeLattice::overdefined()),
            Statement::Call {
                command,
                canonical_command,
                args,
                defs,
                ..
            } if !defs.is_empty()
                && is_scope_alias_call(
                    ctx.registry,
                    canonical_command.as_deref().unwrap_or(command),
                    args,
                ) =>
            {
                DefTyping::Uniform(TypeLattice::overdefined())
            }
            _ => {
                let uses = versions_read(ssa_stmt, ctx.entering);
                let word_ctx = WordTypingCtx {
                    uses: &uses,
                    context: ctx.context,
                    types,
                    values: ctx.values,
                    registry: ctx.registry,
                    known_classes: ctx.known_classes,
                    namespace: ctx.namespace,
                    ssa: ctx.ssa,
                    numbers: ctx.numbers,
                    module: ctx.module,
                };
                evaluate_type_def(stmt, &word_ctx)
            }
        };
        // An element write's base def carries no value type of its own —
        // it refreshes `arr` for whole-array readers only (mirrors SCCP).
        let element_write_base = match &ssa_stmt.statement {
            Statement::AssignConst { name, .. }
            | Statement::AssignExpr { name, .. }
            | Statement::AssignValue { name, .. }
            | Statement::Incr { name, .. }
                if name.contains('(') =>
            {
                ctx.ssa.var_symbol(crate::naming::normalise_var_name(name))
            }
            _ => None,
        };
        for (&var, &ver) in &ssa_stmt.defs {
            let key = (var, ver);
            let old = types
                .get(&key)
                .cloned()
                .unwrap_or_else(TypeLattice::unknown);
            let name = ctx.ssa.var_name(var);
            let def_type = if crate::sccp::is_externally_mutable(
                name,
                ctx.escaping,
                ctx.has_dynamic_variable_trace,
            ) || element_write_base == Some(var)
            {
                TypeLattice::overdefined()
            } else if ssa_stmt.may_defs.contains(&var) {
                // A synthetic may-def: the write may or may not have hit
                // this element, so its type is the JOIN of the prior
                // version's type (recorded as a use) and the written type
                // — `set arr($k) 9` over an INT `arr(a)` stays INT, over a
                // STRING one widens. No prior use (a base refresh from a
                // Call def) → Overdefined.
                match ssa_stmt.uses.get(&var) {
                    Some(prev_ver) => {
                        let prev = types
                            .get(&(var, *prev_ver))
                            .cloned()
                            .unwrap_or_else(TypeLattice::overdefined);
                        let written = match &inferred {
                            DefTyping::Uniform(t) => t.clone(),
                            DefTyping::PerDef(map) => map
                                .get(name)
                                .cloned()
                                .unwrap_or_else(TypeLattice::overdefined),
                        };
                        type_join(&prev, &written)
                    }
                    None => TypeLattice::overdefined(),
                }
            } else {
                let inferred = match &inferred {
                    DefTyping::Uniform(t) => t.clone(),
                    // Positional element typing: a def the map does not
                    // name widens to Overdefined.
                    DefTyping::PerDef(map) => map
                        .get(name)
                        .cloned()
                        .unwrap_or_else(TypeLattice::overdefined),
                };
                refined_by_folded_type(inferred, ctx.folded.get(&key))
            };
            let merged = type_join(&old, &def_type);
            if merged != old {
                types.insert(key, merged);
                changed = true;
            }
        }
    }
    changed
}

/// A definition's static type, refined by the folded type its evaluation
/// states: where the static typing knows nothing — a command with no
/// declared return type, a destructured target — the type the evaluation
/// proved for this call (its stated intrep, or the one the route
/// constructed) is the definition's. A known static type stands: it can
/// carry element facts the folded type does not, and the evaluation's own
/// type is the same fact for every shipped route.
fn refined_by_folded_type(
    inferred: TypeLattice,
    folded: Option<&crate::value_transfer::FoldedType>,
) -> TypeLattice {
    if inferred.kind() == TypeKind::Known {
        return inferred;
    }
    let proved = folded.and_then(|folded| {
        folded.intrep.or(match folded.representation {
            tcl_registry::value_transfer::RepresentationEvidence::Constructed(built) => Some(built),
            tcl_registry::value_transfer::RepresentationEvidence::Unknown => None,
        })
    });
    proved.map_or(inferred, TypeLattice::of)
}

/// Infer a function's overall return type by joining the result types
/// of every executable exit — explicit `Return` terminators *and*
/// fall-through exits.
///
/// `types` is the [`propagate_types`] result for the same function.
/// SSA reaching-defs aren't tracked at terminators, so a `return $x`
/// (or `return [expr {$x}]`) joins over *every* known version of each
/// name — a sound over-approximation.
///
/// A reachable block with no terminator is a *fall-through* exit:
/// control runs off the end of the body and Tcl returns the result of
/// the last command executed (e.g. the empty string of an
/// else-less `if`, or `set`'s value).  That result is not modelled
/// here, so a fall-through contributes `Overdefined` to the join
/// rather than being skipped — without this, a partial-return proc
/// like `if {$c} { return 1 }` would report an overconfident `Int`.
/// Returns `Unknown` only when the function has no executable exit at
/// all.
#[must_use]
pub(crate) fn infer_function_return_type<S: std::hash::BuildHasher>(
    cfg: &CfgFunction,
    sccp: &SccpResult,
    types: &HashMap<ValueKey, TypeLattice>,
    registry: &CommandRegistry,
    known_classes: &HashSet<String, S>,
    ssa: &SsaFunction,
) -> TypeLattice {
    let namespace = function_namespace(&cfg.name);
    // The registry is the dialect-selected one, so it carries the numeral
    // grammar the return literals must be read under (see [`numbers_of`]).
    let numbers = numbers_of(registry);
    // Collapse the versioned type map to a name-keyed map by joining
    // every version of each name — the over-approximation noted above.
    let mut var_types: HashMap<String, TypeLattice> = HashMap::new();
    for ((sym, _ver), t) in types {
        var_types
            .entry(ssa.var_name(*sym).to_owned())
            .and_modify(|acc| *acc = type_join(acc, t))
            .or_insert_with(|| t.clone());
    }

    let mut result: Option<TypeLattice> = None;
    for (bn, block) in &cfg.blocks {
        if !sccp.executable_blocks.contains(bn) {
            continue;
        }
        let t = match &block.terminator {
            Some(Terminator::Return { value, expr, .. }) => {
                if let Some(expr) = expr {
                    infer_expr_type(expr, &var_types, 0, numbers)
                } else if let Some(value) = value {
                    infer_return_value_type(
                        value,
                        &var_types,
                        registry,
                        known_classes,
                        &namespace,
                        numbers,
                    )
                } else {
                    // Bare `return` yields the empty string.
                    TypeLattice::of(TclType::String)
                }
            }
            // Fall-through exit (last-command result, not modelled).
            None => TypeLattice::overdefined(),
            // `Goto` / `Branch` have successors — not exits.
            Some(_) => continue,
        };
        result = Some(match result {
            Some(acc) => type_join(&acc, &t),
            None => t,
        });
    }

    result.unwrap_or_else(TypeLattice::unknown)
}

/// Infer the type of a `return`'s textual value, following the
/// `Statement::AssignValue` arm of [`evaluate_type_def`] but keyed on
/// the version-collapsed `var_types` map.
fn infer_return_value_type<S: std::hash::BuildHasher>(
    value: &str,
    var_types: &HashMap<String, TypeLattice>,
    registry: &CommandRegistry,
    known_classes: &HashSet<String, S>,
    namespace: &str,
    numbers: NumberSyntax,
) -> TypeLattice {
    let stripped = value.trim();
    let config = tcl_lexer::LexerConfig::for_profile(registry.profile());
    // Pure variable reference: inherit the source type.
    if is_pure_var_ref(stripped, config) {
        let name = normalise_var_name(stripped);
        return var_types
            .get(name)
            .cloned()
            .unwrap_or_else(TypeLattice::unknown);
    }
    // Command substitution: `[cmd ...]`.
    if stripped.starts_with('[')
        && stripped.ends_with(']')
        && let Some((cmd, args)) = parse_command_substitution_with_config(stripped, config)
    {
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        return return_type_for_command(registry, &cmd, &arg_refs, known_classes, namespace);
    }
    // String interpolation or other complex value.
    if value.contains('$') || value.contains('[') {
        return TypeLattice::of(TclType::String);
    }
    literal_type(value, numbers)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cfg::{Block, Function};
    use crate::ir::Statement;
    use crate::ssa::{Phi, SsaBlock, SsaFunction, SsaStatement};
    use std::collections::HashSet;
    use tcl_lexer::Span;

    fn registry() -> CommandRegistry {
        CommandRegistry::build_default()
    }

    /// Evaluate one statement's def typing against empty context pieces and
    /// return the lattice a def named `def_name` receives (`DefTyping::PerDef`
    /// defs absent from the map widen to `Overdefined`, matching the
    /// propagation pass).
    fn eval_def(
        stmt: &Statement,
        registry: &CommandRegistry,
        ssa: &SsaFunction,
        def_name: &str,
    ) -> TypeLattice {
        let uses = HashMap::new();
        let types = HashMap::new();
        let values = HashMap::new();
        let known_classes: HashSet<String> = HashSet::new();
        let asked = std::cell::Cell::new(false);
        let ctx = WordTypingCtx {
            uses: &uses,
            context: None,
            types: &types,
            values: &values,
            registry,
            known_classes: &known_classes,
            namespace: "::",
            ssa,
            numbers: numbers_of(registry),
            module: ModuleTyping {
                procedures: None,
                function: "::top",
                asked: &asked,
            },
        };
        match evaluate_type_def(stmt, &ctx) {
            DefTyping::Uniform(t) => t,
            DefTyping::PerDef(map) => map
                .get(def_name)
                .cloned()
                .unwrap_or_else(TypeLattice::overdefined),
        }
    }

    /// A definition the static typing knows nothing of takes the type its
    /// evaluation proved — the stated intrep, else the one the route
    /// constructed — and a known static type stands, element facts and all.
    #[test]
    fn a_folded_type_refines_only_what_the_static_typing_leaves_unknown() {
        use crate::value_transfer::FoldedType;
        use tcl_registry::value_transfer::RepresentationEvidence;
        let stated = FoldedType {
            intrep: Some(TclType::String),
            shape: None,
            representation: RepresentationEvidence::Unknown,
        };
        let built = FoldedType {
            intrep: None,
            shape: None,
            representation: RepresentationEvidence::Constructed(TclType::ByteArray),
        };
        assert_eq!(
            refined_by_folded_type(TypeLattice::overdefined(), Some(&stated)),
            TypeLattice::of(TclType::String)
        );
        assert_eq!(
            refined_by_folded_type(TypeLattice::unknown(), Some(&built)),
            TypeLattice::of(TclType::ByteArray)
        );
        assert_eq!(
            refined_by_folded_type(TypeLattice::of(TclType::List), Some(&stated)),
            TypeLattice::of(TclType::List),
            "a known static type stands"
        );
        assert_eq!(
            refined_by_folded_type(TypeLattice::overdefined(), None),
            TypeLattice::overdefined()
        );
    }

    fn empty_sccp(f: &Function, blocks: &[&str]) -> SccpResult {
        SccpResult {
            explanations: Vec::new(),
            route_tally: crate::value_transfer::RouteTally::default(),
            folded_types: HashMap::new(),
            preserved: HashMap::new(),
            raised: HashSet::default(),
            conditions_catching_errors: HashSet::new(),
            template_plans: Vec::new(),
            selections: Vec::new(),
            existence: HashMap::new(),
            existence_reads: HashMap::new(),
            existence_exits: HashMap::new(),
            existence_entries: HashMap::new(),
            refinements: Vec::new(),
            refinements_at: HashMap::new(),
            value_entries: HashMap::new(),
            query_places: Vec::new(),
            existence_guards: Vec::new(),
            unseen_unset_arms: Vec::new(),
            loop_enumerations: Vec::new(),
            reads_module: false,
            completion: crate::sccp::RunCompletion::default(),
            values: HashMap::new(),
            executable_blocks: blocks
                .iter()
                .map(|n| f.block_id(n).expect("interned block"))
                .collect(),
            executable_edges: HashSet::default(),
            never_taken: HashSet::new(),
            constant_branches: Vec::new(),
        }
    }

    fn assign_const(name: &str, value: &str) -> Statement {
        Statement::AssignConst {
            span: Span::new(0, 0),
            name: name.to_owned(),
            value: value.to_owned(),
            name_braced: false,
            value_span: None,
        }
    }

    fn make_ssa_stmt(ssa: &mut SsaFunction, stmt: Statement, defs: &[(&str, u32)]) -> SsaStatement {
        SsaStatement {
            statement: stmt,
            uses: HashMap::new(),
            defs: defs.iter().map(|&(n, v)| (ssa.intern_var(n), v)).collect(),
            may_defs: std::collections::HashSet::new(),
            quoted_uses: std::collections::HashSet::new(),
            name_only_uses: std::collections::HashSet::new(),
        }
    }

    #[test]
    fn integer_literal_infers_int() {
        let mut f = Function::new("::top", "entry");
        let entry = f.entry;
        f.blocks
            .get_mut(&entry)
            .unwrap()
            .statements
            .push(assign_const("x", "42"));

        let sccp = empty_sccp(&f, &["entry"]);
        let mut ssa = SsaFunction::trivial("::top", entry, f.block_names().to_vec());
        let stmt = make_ssa_stmt(&mut ssa, assign_const("x", "42"), &[("x", 1)]);
        ssa.blocks.insert(
            entry,
            SsaBlock {
                name: "entry".into(),
                phis: Vec::new(),
                statements: vec![stmt],
                entry_versions: HashMap::new(),
                exit_versions: HashMap::new(),
            },
        );
        let x = ssa.var_symbol("x").unwrap();
        let types = propagate_types(
            &f,
            &ssa,
            &sccp,
            &registry(),
            &HashSet::new(),
            &HashSet::new(),
            crate::compilation_unit::ModuleTraceFacts::none(),
        );
        assert_eq!(types.get(&(x, 1)), Some(&TypeLattice::of(TclType::Int)));
    }

    #[test]
    fn incr_infers_int() {
        let stmt = Statement::Incr {
            span: Span::new(0, 0),
            name: "n".to_owned(),
            name_braced: false,
            amount: None,
            amount_braced: false,
            safe_on_uninit: false,
        };
        let ssa = SsaFunction::trivial("::top", BlockId(0), vec!["entry".into()]);
        let t = eval_def(&stmt, &registry(), &ssa, "__def__");
        assert_eq!(t, TypeLattice::of(TclType::Int));
    }

    #[test]
    fn lassign_destructure_defs_are_overdefined_not_command_return_type() {
        // TP: `lassign $pipe a b` writes destructured list *elements*;
        // `lassign`'s own `return_type` (List — the *leftover* elements) must
        // not be broadcast onto the targets. Pre-fix, both `a` and `b` were
        // typed LIST, so a later channel-position use (`puts $a ...`) would
        // falsely fire W126 ("has type LIST, not CHANNEL") — see FP-STY-04.
        // The typing now comes from the registry's `VarWriteTyping` for
        // `lassign` (`Destructured`), not a def-count heuristic.
        let stmt = Statement::Call {
            span: Span::new(0, 0),
            command: "lassign".to_owned(),
            canonical_command: None,
            args: vec!["$pipe".to_owned(), "a".to_owned(), "b".to_owned()],
            defs: vec!["a".to_owned(), "b".to_owned()],
            reads: Vec::new(),
            reads_own_defs: false,
            safe_on_uninit: false,
            tokens: None,
            foreach_groups: None,
        };
        let ssa = SsaFunction::trivial("::top", BlockId(0), vec!["entry".into()]);
        let t = eval_def(&stmt, &registry(), &ssa, "__def__");
        assert_eq!(t, TypeLattice::overdefined());
    }

    #[test]
    fn lassign_single_destructure_def_is_overdefined_not_list() {
        // A *single*-target `lassign $l x` is the case a `defs.len() > 1`
        // heuristic misses — one write falls
        // through to `lassign`'s `List` return type, so `x` is typed LIST and
        // `expr {$x + 1}` fired a bogus S100. The registry's `Destructured`
        // typing widens it to OVERDEFINED regardless of target count.
        let stmt = Statement::Call {
            span: Span::new(0, 0),
            command: "lassign".to_owned(),
            canonical_command: None,
            args: vec!["$point".to_owned(), "x".to_owned()],
            defs: vec!["x".to_owned()],
            reads: Vec::new(),
            reads_own_defs: false,
            safe_on_uninit: false,
            tokens: None,
            foreach_groups: None,
        };
        let ssa = SsaFunction::trivial("::top", BlockId(0), vec!["entry".into()]);
        let t = eval_def(&stmt, &registry(), &ssa, "__def__");
        assert_eq!(t, TypeLattice::overdefined());
    }

    #[test]
    fn single_def_command_still_uses_its_declared_return_type() {
        // TN control: a command that writes exactly one variable (`append`)
        // legitimately shares its return value with that variable — its
        // `VarWriteTyping` is the default `ReturnValue`, so it must keep taking
        // the declared return type (`String`), not widen to OVERDEFINED.
        let stmt = Statement::Call {
            span: Span::new(0, 0),
            command: "append".to_owned(),
            canonical_command: None,
            args: vec!["result".to_owned(), "x".to_owned()],
            defs: vec!["result".to_owned()],
            reads: Vec::new(),
            reads_own_defs: true,
            safe_on_uninit: true,
            tokens: None,
            foreach_groups: None,
        };
        let ssa = SsaFunction::trivial("::top", BlockId(0), vec!["entry".into()]);
        let t = eval_def(&stmt, &registry(), &ssa, "__def__");
        assert_eq!(t, TypeLattice::of(TclType::String));
    }

    #[test]
    fn unannotated_multi_def_call_stays_overdefined_not_return_type() {
        // A call that writes SEVERAL variables under the default `ReturnValue`
        // typing must not broadcast its return type onto all of them: a `try`
        // returns what its body returns, not the message and options its
        // handlers bind, and typing `msg`/`result`/`opts` alike would wrongly
        // fire S100/W126. The default arm's multi-def guard keeps them
        // OVERDEFINED.
        let stmt = Statement::Call {
            span: Span::new(0, 0),
            command: "try".to_owned(),
            canonical_command: None,
            args: vec![
                "{set msg hello}".to_owned(),
                "on".to_owned(),
                "error".to_owned(),
                "{result opts}".to_owned(),
                "{}".to_owned(),
            ],
            defs: vec!["msg".to_owned(), "result".to_owned(), "opts".to_owned()],
            reads: Vec::new(),
            reads_own_defs: false,
            safe_on_uninit: false,
            tokens: None,
            foreach_groups: None,
        };
        let ssa = SsaFunction::trivial("::top", BlockId(0), vec!["entry".into()]);
        let t = eval_def(&stmt, &registry(), &ssa, "__def__");
        assert_eq!(t, TypeLattice::overdefined());
    }

    /// The variables `catch` writes hold the script's result and its options
    /// dictionary, not the integer completion code it returns: its registry
    /// entry declares them destructured, so a call that writes only the result
    /// variable types it as nothing known either.
    #[test]
    fn a_catch_result_variable_is_overdefined_not_the_completion_code() {
        for (args, defs) in [
            (vec!["{foo}", "msg"], vec!["msg"]),
            (vec!["{foo}", "msg", "opts"], vec!["msg", "opts"]),
        ] {
            let stmt = Statement::Call {
                span: Span::new(0, 0),
                command: "catch".to_owned(),
                canonical_command: None,
                args: args.into_iter().map(str::to_owned).collect(),
                defs: defs.into_iter().map(str::to_owned).collect(),
                reads: Vec::new(),
                reads_own_defs: false,
                safe_on_uninit: false,
                tokens: None,
                foreach_groups: None,
            };
            let ssa = SsaFunction::trivial("::top", BlockId(0), vec!["entry".into()]);
            let t = eval_def(&stmt, &registry(), &ssa, "__def__");
            assert_eq!(t, TypeLattice::overdefined(), "{stmt:?}");
        }
    }

    /// End-to-end lattice checks for the registry-driven `VarWriteTyping`:
    /// each destructuring writer types its side-effect target correctly,
    /// distinct from its return type.
    #[test]
    fn var_write_typing_shapes_destructure_target_types() {
        use crate::compilation_unit::CompilationUnit;

        // Helper: does any version of `name` carry a KNOWN type `t`?
        fn any_known(fu: &crate::compilation_unit::FunctionUnit, name: &str, t: TclType) -> bool {
            fu.types.iter().any(|((sym, _), lat)| {
                fu.ssa.var_name(*sym) == name
                    && lat.kind() == TypeKind::Known
                    && lat.tcl_type() == Some(t)
            })
        }
        // Helper: is every version of `name` non-Known (OVERDEFINED/UNKNOWN)?
        fn none_known(fu: &crate::compilation_unit::FunctionUnit, name: &str) -> bool {
            fu.types
                .iter()
                .filter(|((sym, _), _)| fu.ssa.var_name(*sym) == name)
                .all(|(_, lat)| lat.kind() != TypeKind::Known)
        }

        // `lassign` element target — OVERDEFINED, never List.
        let cu = CompilationUnit::build_for("set p [list 1 2 3]\nlassign $p x", &registry(), false);
        let fu = &cu.top_level;
        assert!(
            none_known(fu, "x"),
            "lassign target must not carry a Known type: {:?}",
            fu.types
        );

        // `regexp` capture — OVERDEFINED, never Int (the match count).
        let cu = CompilationUnit::build_for("regexp {(.)} $s c", &registry(), false);
        let fu = &cu.top_level;
        assert!(none_known(fu, "c"), "regexp capture must not be Known Int");
        // Over exact operands the route writes the capture: the
        // String it matched, still never the count.
        let cu = CompilationUnit::build_for("regexp {(.)} abc c", &registry(), false);
        let fu = &cu.top_level;
        assert!(
            any_known(fu, "c", TclType::String) && !any_known(fu, "c", TclType::Int),
            "a written regexp capture is the String it matched: {:?}",
            fu.types
        );

        // `scan` target — OVERDEFINED (format-dependent), never Int.
        let cu = CompilationUnit::build_for("scan $s %s word", &registry(), false);
        let fu = &cu.top_level;
        assert!(none_known(fu, "word"), "scan target must not be Known Int");
        // Over exact operands the route writes the conversion: the
        // String `%s` built, still never the count.
        let cu = CompilationUnit::build_for("scan hello %s word", &registry(), false);
        let fu = &cu.top_level;
        assert!(
            any_known(fu, "word", TclType::String) && !any_known(fu, "word", TclType::Int),
            "a written scan target is the String its conversion built: {:?}",
            fu.types
        );

        // `binary scan` target (subcommand-level typing) — OVERDEFINED.
        let cu = CompilationUnit::build_for("binary scan $d a3 chars", &registry(), false);
        let fu = &cu.top_level;
        assert!(
            none_known(fu, "chars"),
            "binary scan target must not be Known Int"
        );

        // `gets chan line` — Fixed(String): the target is the read line, a
        // String, not the character count the two-arg form returns.
        let cu = CompilationUnit::build_for("gets $ch line", &registry(), false);
        let fu = &cu.top_level;
        assert!(
            any_known(fu, "line", TclType::String),
            "gets target must be Known String: {:?}",
            fu.types
        );

        // `lpop listVar` — Fixed(List): the variable is left holding the
        // shortened list, not the popped element (String) it returns.
        let cu = CompilationUnit::build_for("set l [list 1 2 3]\nlpop l", &registry(), false);
        let fu = &cu.top_level;
        assert!(
            any_known(fu, "l", TclType::List),
            "lpop target must be Known List, not the element return type: {:?}",
            fu.types
        );
    }

    #[test]
    fn float_literal_infers_double() {
        let t = literal_type("3.14", NumberSyntax::Tcl90);
        assert_eq!(t, TypeLattice::of(TclType::Double));
    }

    #[test]
    fn bool_literal_infers_boolean() {
        let t = literal_type("true", NumberSyntax::Tcl90);
        assert_eq!(t, TypeLattice::of(TclType::Boolean));
        let t2 = literal_type("false", NumberSyntax::Tcl90);
        assert_eq!(t2, TypeLattice::of(TclType::Boolean));
    }

    #[test]
    fn string_literal_infers_string() {
        let t = literal_type("hello", NumberSyntax::Tcl90);
        assert_eq!(t, TypeLattice::of(TclType::String));
    }

    #[test]
    fn hex_and_binary_literals_infer_int() {
        // Hex / binary literals store an INT intrep (`set n 0x80; incr n` is
        // one clean parse, not per-iteration shimmer).
        for lit in ["0x80", "0X1f", "-0xFF", "0b1010", "0B1", "+0x0"] {
            assert_eq!(
                literal_type(lit, NumberSyntax::Tcl90),
                TypeLattice::of(TclType::Int),
                "{lit} should be INT"
            );
        }
        // Octal `0o…` and non-integer hex stay STRING (set-statement classifier).
        assert_eq!(
            literal_type("0o17", NumberSyntax::Tcl90),
            TypeLattice::of(TclType::String)
        );
        assert_eq!(
            literal_type("0xZZ", NumberSyntax::Tcl90),
            TypeLattice::of(TclType::String)
        );
    }

    /// The literal classifiers read numerals under the *target release's*
    /// grammar, and the set/expr divergence on `0o…` survives it.
    ///
    /// The matrix (from the C release sources): `0x` in every release; `0o`/`0b`
    /// from 8.5; `0d` and `_` separators from 9.0; a bare leading zero is octal
    /// up to 8.6 and decimal from 9.0. A spelling the release does not have is
    /// not a numeral — a bareword in expr context (`Numeric`, since an `expr`
    /// still yields a number) and a plain `String` after `set`.
    #[test]
    fn literal_classifiers_follow_the_release_numeral_matrix() {
        use NumberSyntax::{Tcl84, Tcl85, Tcl90};
        let set_type = |lit: &str, n| literal_type(lit, n).tcl_type();
        let expr_type = |lit: &str, n| expr_literal_type(lit, n).tcl_type();

        // `0o17`: the deliberate divergence. From 8.5 it is an `Int` in expr
        // context but stays `String` after `set` (its canonical intrep, `15`,
        // differs from the source text). Under 8.4 there is no `0o` prefix at
        // all, so it is a bareword either way.
        for syntax in [Tcl85, Tcl90] {
            assert_eq!(
                set_type("0o17", syntax),
                Some(TclType::String),
                "{syntax:?}"
            );
            assert_eq!(expr_type("0o17", syntax), Some(TclType::Int), "{syntax:?}");
        }
        assert_eq!(set_type("0o17", Tcl84), Some(TclType::String));
        assert_eq!(expr_type("0o17", Tcl84), Some(TclType::Numeric));

        // `0d99` — the 9.0-only decimal prefix.
        assert_eq!(set_type("0d99", Tcl90), Some(TclType::Int));
        assert_eq!(expr_type("0d99", Tcl90), Some(TclType::Int));
        for syntax in [Tcl84, Tcl85] {
            assert_eq!(
                set_type("0d99", syntax),
                Some(TclType::String),
                "{syntax:?}"
            );
            assert_eq!(
                expr_type("0d99", syntax),
                Some(TclType::Numeric),
                "{syntax:?}"
            );
        }

        // `1_000` — 9.0-only digit separators.
        assert_eq!(set_type("1_000", Tcl90), Some(TclType::Int));
        assert_eq!(expr_type("1_000", Tcl90), Some(TclType::Int));
        for syntax in [Tcl84, Tcl85] {
            assert_eq!(
                set_type("1_000", syntax),
                Some(TclType::String),
                "{syntax:?}"
            );
            assert_eq!(
                expr_type("1_000", syntax),
                Some(TclType::Numeric),
                "{syntax:?}"
            );
        }

        // `0b101` — 8.5 onward.
        assert_eq!(set_type("0b101", Tcl84), Some(TclType::String));
        assert_eq!(expr_type("0b101", Tcl84), Some(TclType::Numeric));
        for syntax in [Tcl85, Tcl90] {
            assert_eq!(set_type("0b101", syntax), Some(TclType::Int), "{syntax:?}");
            assert_eq!(expr_type("0b101", syntax), Some(TclType::Int), "{syntax:?}");
        }

        // A radix-invalid digit is never a numeral, in any release.
        for syntax in [Tcl84, Tcl85, Tcl90] {
            for bad in ["0o8", "0xZZ"] {
                assert_eq!(
                    set_type(bad, syntax),
                    Some(TclType::String),
                    "{bad} under {syntax:?}"
                );
                assert_eq!(
                    expr_type(bad, syntax),
                    Some(TclType::Numeric),
                    "{bad} under {syntax:?}"
                );
            }
        }

        // A bare leading zero is an integer in every release (only its *value*
        // differs: 493 up to 8.6, 755 from 9.0 — see `intervals`), while `08`
        // is a broken octal up to 8.6 and plain decimal 8 from 9.0.
        for syntax in [Tcl84, Tcl85, Tcl90] {
            assert_eq!(set_type("0755", syntax), Some(TclType::Int), "{syntax:?}");
            assert_eq!(expr_type("0755", syntax), Some(TclType::Int), "{syntax:?}");
        }
        for syntax in [Tcl84, Tcl85] {
            assert_eq!(set_type("08", syntax), Some(TclType::String), "{syntax:?}");
            assert_eq!(
                expr_type("08", syntax),
                Some(TclType::Numeric),
                "{syntax:?}"
            );
        }
        assert_eq!(set_type("08", Tcl90), Some(TclType::Int));
        assert_eq!(expr_type("08", Tcl90), Some(TclType::Int));
    }

    #[test]
    fn phi_joins_types_from_executable_preds() {
        // A minimal two-block CFG: entry → exit.
        // The phi in exit merges version 1 (INT) from entry.
        let mut cfg = Function::new("::top", "entry");
        let entry = cfg.entry;
        let exit = cfg.intern_block("exit");
        cfg.blocks.insert(exit, Block::new("exit"));
        cfg.blocks.get_mut(&entry).unwrap().terminator = Some(crate::cfg::Terminator::Goto {
            target: exit,
            span: None,
        });

        let mut ssa = SsaFunction::trivial("::top", entry, cfg.block_names().to_vec());
        let x = ssa.intern_var("x");
        let phi = Phi {
            name: x,
            version: 2,
            incoming: [(entry, 1u32)].into_iter().collect(),
        };
        let entry_stmt = make_ssa_stmt(&mut ssa, assign_const("x", "10"), &[("x", 1)]);
        ssa.blocks.insert(
            entry,
            SsaBlock {
                name: "entry".into(),
                phis: Vec::new(),
                statements: vec![entry_stmt],
                entry_versions: HashMap::new(),
                exit_versions: HashMap::new(),
            },
        );
        ssa.blocks.insert(
            exit,
            SsaBlock {
                name: "exit".into(),
                phis: vec![phi],
                statements: Vec::new(),
                entry_versions: HashMap::new(),
                exit_versions: HashMap::new(),
            },
        );

        let mut sccp = empty_sccp(&cfg, &["entry", "exit"]);
        sccp.executable_edges.insert((entry, exit));

        let types = propagate_types(
            &cfg,
            &ssa,
            &sccp,
            &registry(),
            &HashSet::new(),
            &HashSet::new(),
            crate::compilation_unit::ModuleTraceFacts::none(),
        );
        // x@1 (entry) should be Int.
        assert_eq!(types.get(&(x, 1)), Some(&TypeLattice::of(TclType::Int)));
        // x@2 (phi in exit) should propagate Int from entry.
        assert_eq!(types.get(&(x, 2)), Some(&TypeLattice::of(TclType::Int)));
    }

    /// `AssignValue` with a pure variable reference inherits the source type.
    #[test]
    fn assign_value_pure_var_ref_inherits_type() {
        use crate::compilation_unit::CompilationUnit;
        let cu = CompilationUnit::build_for("set x 42\nset y $x", &registry(), false);
        let fu = &cu.top_level;
        // x should be Int; y (which copies x) should also be Int.
        let x_is_int = fu.types.iter().any(|((name, _), t)| {
            fu.ssa.var_name(*name) == "x" && t.tcl_type() == Some(TclType::Int)
        });
        let y_is_int = fu.types.iter().any(|((name, _), t)| {
            fu.ssa.var_name(*name) == "y" && t.tcl_type() == Some(TclType::Int)
        });
        assert!(x_is_int, "expected x to be Int");
        assert!(y_is_int, "expected y to inherit Int type from x");
    }

    /// An aliased `set` (`interp alias {} myset {} set`) keeps its runtime
    /// `Call` shape, but its single def takes the *value word's* intrep — the
    /// canonical-command value-passthrough. `myset x 5` types x as Int, exactly
    /// as `set x 5` would, rather than an opaque OVERDEFINED `Call`.
    #[test]
    fn aliased_set_call_types_def_from_value() {
        use crate::compilation_unit::CompilationUnit;
        let cu = CompilationUnit::build_for(
            "interp alias {} myset {} set\nproc ::g {} { myset x 5\n return $x }",
            &registry(),
            false,
        );
        let fu = cu.function("::g").unwrap();
        let x_is_int = fu.types.iter().any(|((name, _), t)| {
            fu.ssa.var_name(*name) == "x" && t.tcl_type() == Some(TclType::Int)
        });
        assert!(
            x_is_int,
            "aliased `myset x 5` should type x as Int (value passthrough): {:?}",
            fu.types
                .iter()
                .map(|((n, v), t)| (fu.ssa.var_name(*n), *v, t.to_string()))
                .collect::<Vec<_>>()
        );
    }

    /// `AssignValue` with a command substitution uses the command's return type.
    #[test]
    fn assign_value_command_sub_uses_return_type() {
        use crate::compilation_unit::CompilationUnit;
        // `llength` returns Int per the registry.
        let cu =
            CompilationUnit::build_for("set lst {a b c}\nset n [llength $lst]", &registry(), false);
        let fu = &cu.top_level;
        let n_is_int = fu.types.iter().any(|((name, _), t)| {
            fu.ssa.var_name(*name) == "n" && t.tcl_type() == Some(TclType::Int)
        });
        assert!(n_is_int, "expected n to be Int (llength return type)");
    }

    /// A `dict set VAR k [Class new]` collection retrieved by `dict get` types
    /// the element as the class (the collection-of-objects shape).
    #[test]
    fn dict_of_objects_retrieval_types_element() {
        use crate::compilation_unit::CompilationUnit;
        let src = "oo::class create Pin { method cfg {args} {} }\n\
                   dict set pins a [Pin new]\n\
                   set p [dict get $pins a]\n";
        let cu = CompilationUnit::build_for(src, &registry(), false);
        let fu = &cu.top_level;
        let pins_ok = fu.types.iter().any(|((name, _), t)| {
            fu.ssa.var_name(*name) == "pins" && t.element_class() == Some("::Pin")
        });
        assert!(
            pins_ok,
            "pins should be Dict<OBJECT(::Pin)>; got {:?}",
            fu.types
                .iter()
                .map(|((n, v), t)| (fu.ssa.var_name(*n), *v, t.to_string()))
                .collect::<Vec<_>>()
        );
        let p_ok = fu.types.iter().any(|((name, _), t)| {
            fu.ssa.var_name(*name) == "p"
                && t.tcl_type() == Some(TclType::Object)
                && t.class_name() == Some("::Pin")
        });
        assert!(p_ok, "p (dict get) should be OBJECT(::Pin)");
    }

    /// A `lappend VAR [Class new]` list retrieved by `lindex` types the element.
    #[test]
    fn list_of_objects_lindex_types_element() {
        use crate::compilation_unit::CompilationUnit;
        let src = "oo::class create Pin {}\n\
                   lappend pins [Pin new]\n\
                   set p [lindex $pins 0]\n";
        let cu = CompilationUnit::build_for(src, &registry(), false);
        let fu = &cu.top_level;
        let p_ok = fu.types.iter().any(|((name, _), t)| {
            fu.ssa.var_name(*name) == "p"
                && t.tcl_type() == Some(TclType::Object)
                && t.class_name() == Some("::Pin")
        });
        assert!(p_ok, "p (lindex) should be OBJECT(::Pin)");
    }

    /// A collection written with two *different* object classes is not
    /// homogeneous, so the element class widens away (retrieval stays untyped).
    #[test]
    fn heterogeneous_object_collection_drops_element_class() {
        use crate::compilation_unit::CompilationUnit;
        let src = "oo::class create A {}\noo::class create B {}\n\
                   dict set d k1 [A new]\n\
                   dict set d k2 [B new]\n";
        let cu = CompilationUnit::build_for(src, &registry(), false);
        let fu = &cu.top_level;
        // The latest `d` version must not claim a single element class.
        let widened = fu
            .types
            .iter()
            .filter(|((name, _), _)| fu.ssa.var_name(*name) == "d")
            .all(|((_, ver), t)| *ver < 2 || t.element_class().is_none());
        assert!(widened, "mixed-class dict must drop its element class");
    }

    // expr type-inference precision

    /// Infer the type of a standalone expression string (no SSA
    /// context — variable refs stay `Unknown`), under the Tcl 9.0 numeral
    /// grammar.
    fn infer_str(src: &str) -> TypeLattice {
        infer_str_dialect(src, None)
    }

    /// As [`infer_str`] but parses under `dialect` (the iRules string
    /// predicates only tokenise as operators in the iRules dialect) and reads
    /// numerals under that dialect's grammar.
    fn infer_str_dialect(
        src: &str,
        dialect: Option<&'static tcl_dialect::DialectProfile>,
    ) -> TypeLattice {
        let node = crate::parse_expr_for_profile(src, dialect);
        infer_expr_type(
            &node,
            &HashMap::new(),
            0,
            crate::intervals::numbers_for_dialect(dialect),
        )
    }

    #[test]
    fn math_function_calls_infer_their_return_type() {
        // (a) sqrt → Double, int → Int, bool → Boolean.
        assert_eq!(infer_str("sqrt(2.0)").tcl_type(), Some(TclType::Double));
        assert_eq!(infer_str("sin($x)").tcl_type(), Some(TclType::Double));
        assert_eq!(infer_str("int($x)").tcl_type(), Some(TclType::Int));
        assert_eq!(infer_str("wide($x)").tcl_type(), Some(TclType::Int));
        assert_eq!(infer_str("isnan($x)").tcl_type(), Some(TclType::Boolean));
        // abs is identity: abs(2) keeps the operand's Int type.
        assert_eq!(infer_str("abs(2)").tcl_type(), Some(TclType::Int));
        // max/min join operands: max(1, 2) stays Int.
        assert_eq!(infer_str("max(1, 2)").tcl_type(), Some(TclType::Int));
        // Tcl 9.1 C99 functions (TIP 745): double-valued, except `signbit`.
        for f in [
            "acosh", "cbrt", "exp2", "log2", "trunc", "erf", "expm1", "logb",
        ] {
            assert_eq!(
                infer_str(&format!("{f}($x)")).tcl_type(),
                Some(TclType::Double),
                "{f} should infer Double",
            );
        }
        assert_eq!(infer_str("signbit($x)").tcl_type(), Some(TclType::Boolean));
        // The rest of TIP 521's classification family answers 0 or 1 like
        // `isnan` (tclsh 9.0 and 9.1: `isfinite(1.0)` is 1, `isunordered(1,
        // 2)` is 0); the table this reads classes them as `isnan` is.
        for f in ["isfinite", "isnormal", "issubnormal"] {
            assert_eq!(
                infer_str(&format!("{f}($x)")).tcl_type(),
                Some(TclType::Boolean),
                "{f} should infer Boolean",
            );
        }
        assert_eq!(
            infer_str("isunordered($x, 1)").tcl_type(),
            Some(TclType::Boolean)
        );
        // Unknown function → Numeric (conservative).
        assert_eq!(infer_str("nope($x)").tcl_type(), Some(TclType::Numeric));
    }

    /// `infer_expr_type` (and its
    /// mutually-recursive helper `expr_call_type`) recurse once per
    /// `ExprNode` operator-tree level, so both need a depth cap.
    /// A long left-associative `1+1+1+…` chain parses *iteratively* (the
    /// Pratt parser's own `MAX_EXPR_DEPTH` never trips — it builds the
    /// left-nested `Binary` spine in a loop), so it hands this walker an
    /// arbitrarily deep tree the parser cap does not bound. Empirically that
    /// unguarded walk overflowed the native stack (SIGABRT) in the low
    /// thousands of levels on a 2 MiB thread (`cargo test`'s per-test
    /// default). 3000 is comfortably past both that crash range and
    /// `MAX_EXPR_NODE_DEPTH` (256); the assertion is that inference returns
    /// at all, not what it returns. Also exercises `expr_call_type` via the
    /// nested-`min(…)` variant.
    #[test]
    fn deeply_nested_expr_type_inference_survives() {
        let chain = format!("1{}", "+1".repeat(3000));
        // Returns without overflowing the stack; the value is unspecified
        // past the cap (a conservative `overdefined`/`numeric`).
        let _ = infer_str(&chain);

        // Drive the `expr_call_type` side of the same recursion cluster with
        // a tree built directly — nested `min(min(…))` *source* would trip
        // the Pratt parser's own `MAX_EXPR_DEPTH` first (function-call
        // nesting recurses the parser, unlike the iterative binary chain
        // above), so build the deep `Call` spine by hand to reach this
        // walker unbounded.
        let mut node = ExprNode::Literal {
            text: "1".to_owned(),
            start: 0,
            end: 1,
        };
        for _ in 0..3000 {
            node = ExprNode::Call {
                function: "abs".to_owned(),
                args: vec![node],
                start: 0,
                end: 1,
            };
        }
        let _ = infer_expr_type(&node, &HashMap::new(), 0, NumberSyntax::Tcl90);
    }

    /// Companion to `deeply_nested_expr_type_inference_survives`: moderate
    /// nesting (well under `MAX_EXPR_NODE_DEPTH`) must still infer exactly as
    /// before — the cap changes nothing for realistic input. A 100-deep
    /// all-integer additive chain is unambiguously `Int`.
    #[test]
    fn moderate_depth_expr_type_inference_unchanged() {
        let chain = format!("1{}", "+1".repeat(100));
        assert_eq!(infer_str(&chain).tcl_type(), Some(TclType::Int));
    }

    #[test]
    fn bitwise_and_shift_ops_infer_int() {
        // (c) bitwise / shift force Int even with untyped operands.
        for src in ["$x & $y", "$x | $y", "$x ^ $y", "$x << 2", "$x >> 2"] {
            assert_eq!(
                infer_str(src).tcl_type(),
                Some(TclType::Int),
                "expected Int for `{src}`",
            );
        }
    }

    #[test]
    fn irules_string_predicates_infer_boolean() {
        // (b) the iRules string predicates were falling through to
        // overdefined; they are Boolean.
        for src in [
            "$s contains \"x\"",
            "$s starts_with \"x\"",
            "$s ends_with \"x\"",
            "$s equals \"x\"",
            "$s matches_glob \"x*\"",
            "$s matches_regex \"x.\"",
        ] {
            let t = infer_str_dialect(src, Some(tcl_dialect::DialectProfile::irules()));
            assert_eq!(
                t.tcl_type(),
                Some(TclType::Boolean),
                "expected Boolean for `{src}`, got {t:?}",
            );
        }
    }

    #[test]
    fn arithmetic_promotes_double() {
        // `_arithmetic_result`: int + double → Double (was Numeric).
        assert_eq!(infer_str("3 + 2.0").tcl_type(), Some(TclType::Double));
        // int + int → Int.
        assert_eq!(infer_str("3 + 4").tcl_type(), Some(TclType::Int));
    }

    #[test]
    fn expr_context_literal_typing() {
        // Every integer spelling tokenises to Int in expr context — including
        // octal `0o…`, which the set-statement classifier keeps as String.
        assert_eq!(infer_str("0o17").tcl_type(), Some(TclType::Int));
        assert_eq!(infer_str("0xff").tcl_type(), Some(TclType::Int));
        assert_eq!(infer_str("0b1010").tcl_type(), Some(TclType::Int));
        assert_eq!(infer_str("42").tcl_type(), Some(TclType::Int));
        assert_eq!(infer_str("3.14").tcl_type(), Some(TclType::Double));
        // The set-statement classifier still keeps octal as String.
        assert_eq!(
            literal_type("0o17", NumberSyntax::Tcl90),
            TypeLattice::of(TclType::String)
        );
        // An unrecognised literal degrades to Numeric in expr context
        // (the set-statement classifier would say String).
        assert_eq!(
            expr_literal_type("nope", NumberSyntax::Tcl90).tcl_type(),
            Some(TclType::Numeric)
        );
    }

    #[test]
    fn bitnot_coerces_to_int() {
        // `~$x` always yields Int, regardless of the operand's type
        // (was leaking the operand type via the identity arm).
        assert_eq!(infer_str("~$x").tcl_type(), Some(TclType::Int));
        assert_eq!(infer_str("~3.5").tcl_type(), Some(TclType::Int));
    }

    #[test]
    fn scope_alias_commands_detected() {
        let reg = registry();
        let one = |s: &str| vec![s.to_owned()];
        assert!(is_scope_alias_call(&reg, "global", &one("g")));
        assert!(is_scope_alias_call(&reg, "variable", &one("v")));
        assert!(is_scope_alias_call(
            &reg,
            "upvar",
            &["0".into(), "x".into(), "y".into()]
        ));
        assert!(is_scope_alias_call(
            &reg,
            "namespace",
            &["upvar".into(), "ns".into(), "x".into(), "y".into()]
        ));
        assert!(is_scope_alias_call(
            &reg,
            "my",
            &["variable".into(), "count".into()]
        ));
        // A plain command (and `namespace eval`) is not a scope alias.
        assert!(!is_scope_alias_call(&reg, "set", &["x".into(), "1".into()]));
        assert!(!is_scope_alias_call(
            &reg,
            "namespace",
            &["eval".into(), "ns".into(), "body".into()]
        ));
        // `my`'s other subcommands (an arbitrary method name) are not scope
        // aliases — only the reserved `variable` word is.
        assert!(!is_scope_alias_call(&reg, "my", &["touch".into()]));
    }

    #[test]
    fn scope_alias_def_widens_to_overdefined() {
        use crate::compilation_unit::CompilationUnit;
        // `variable counter` imports an externally-determined variable; its
        // def must be OVERDEFINED, not the nominal return type of `variable`.
        let cu = CompilationUnit::build_for(
            "proc ::f {} { variable counter\n return $counter }",
            &registry(),
            false,
        );
        let fu = cu.function("::f").unwrap();
        let widened = fu.types.iter().any(|((n, _), t)| {
            fu.ssa.var_name(*n) == "counter" && t.kind() == TypeKind::Overdefined
        });
        assert!(
            widened,
            "scope-aliased 'counter' should be OVERDEFINED: {:?}",
            fu.types
        );
    }

    #[test]
    fn conditionally_assigned_param_merges_to_overdefined() {
        use crate::compilation_unit::CompilationUnit;
        // A parameter assigned in only one arm must NOT be
        // typed from that arm alone. The merge phi joins the live-in
        // (caller-supplied, unknown → OVERDEFINED) with the assigned-arm Int,
        // so the merged type is OVERDEFINED — never Known Int.
        let cu = CompilationUnit::build_for(
            "proc ::p {c x} { if {$c} { set x 5 }\n return $x }",
            &registry(),
            false,
        );
        let fu = cu.function("::p").unwrap();
        // (TP) The merge phi for `x` is OVERDEFINED.
        let has_overdefined = fu
            .types
            .iter()
            .any(|((n, _), t)| fu.ssa.var_name(*n) == "x" && t.kind() == TypeKind::Overdefined);
        assert!(
            has_overdefined,
            "conditionally-assigned param 'x' should merge to OVERDEFINED: {:?}",
            fu.types
        );
        // (FP guard) The assigned arm (`set x 5`) is *still* typed Known Int —
        // the fix widens only the merge, not the definite assignment. Exactly
        // one `x` version is Known Int (the assigned arm) and one is
        // OVERDEFINED (the phi); pre-fix, the phi would also be Known Int.
        let known_int_count = fu
            .types
            .iter()
            .filter(|((n, _), t)| {
                fu.ssa.var_name(*n) == "x" && matches!(t.tcl_type(), Some(TclType::Int))
            })
            .count();
        assert_eq!(
            known_int_count, 1,
            "only the assigned arm of 'x' should be Known Int (not the phi): {:?}",
            fu.types
        );
    }

    #[test]
    fn unconditionally_assigned_param_still_typed() {
        use crate::compilation_unit::CompilationUnit;
        // (FP guard): an *unconditionally* reassigned local is
        // still typed from its definition — the version-0 join only applies
        // when a live-in genuinely reaches the merge. Here `y` is set on every
        // path, so its post-assignment type stays Known Int.
        let cu = CompilationUnit::build_for(
            "proc ::q {c} { set y 5\n if {$c} { set y 7 } else { set y 9 }\n return $y }",
            &registry(),
            false,
        );
        let fu = cu.function("::q").unwrap();
        let all_int = fu
            .types
            .iter()
            .filter(|((n, _), _)| fu.ssa.var_name(*n) == "y")
            .all(|(_, t)| {
                matches!(t.tcl_type(), Some(TclType::Int)) || t.kind() == TypeKind::Unknown
            });
        assert!(
            all_int,
            "unconditionally-assigned 'y' should stay Int on every path: {:?}",
            fu.types
        );
    }

    // registry-driven container element inference (type-tracking.md).

    /// Helper: the joined lattice of every version of `var` in `func`.
    fn type_of(
        cu: &crate::compilation_unit::CompilationUnit,
        func: &str,
        var: &str,
    ) -> TypeLattice {
        let fu = cu.unit_labelled(func).unwrap();
        let mut acc = TypeLattice::unknown();
        for ((sym, ver), t) in fu.types.iter() {
            if *ver > 0 && fu.ssa.var_name(*sym) == var {
                acc = type_join(&acc, t);
            }
        }
        acc
    }

    /// Elements are shared objects — a committed computed element
    /// keeps its intrep inside the list, and `lindex` retrieves it.
    #[test]
    fn list_builder_tracks_committed_element_and_lindex_retrieves_it() {
        use crate::compilation_unit::CompilationUnit;
        let cu = CompilationUnit::build_for(
            "set l [list [expr {2**20}] other]\nset first [lindex $l 0]",
            &registry(),
            false,
        );
        let l = type_of(&cu, "::top", "l");
        assert_eq!(l.tcl_type(), Some(TclType::List), "{l}");
        let elements = l.elements().expect("tracked elements").clone();
        assert_eq!(elements.known_len(), Some(2), "{l}");
        assert!(
            matches!(elements.shape_at(0), Some(s) if s.is_numeric_family()),
            "committed element 0 keeps its numeric intrep: {l}"
        );
        assert_eq!(
            elements.shape_at(1),
            None,
            "a literal word stays agnostic: {l}"
        );
        let first = type_of(&cu, "::top", "first");
        assert!(
            matches!(first.single_shape(), Some(s) if s.is_numeric_family()),
            "lindex retrieves the element's shape: {first}"
        );
    }

    /// Arity is a fact even with unknown element values: `[list $a $b]`
    /// provably has two elements.
    #[test]
    fn list_builder_tracks_arity_of_unknown_words() {
        use crate::compilation_unit::CompilationUnit;
        let cu = CompilationUnit::build_for(
            "proc f {a b} { set l [list $a $b]\n return $l }",
            &registry(),
            false,
        );
        let l = type_of(&cu, "::f", "l");
        assert_eq!(
            l.elements().and_then(Elements::known_len),
            Some(2),
            "arity of [list $a $b] is exactly 2: {l}"
        );
    }

    /// The old object-collection behaviour, now through general elements:
    /// `lappend`ing constructed objects yields `List<OBJECT(C)*>` and a
    /// `lassign` / `lindex` retrieval resolves the class.
    #[test]
    fn lassign_of_committed_object_list_types_targets() {
        use crate::compilation_unit::CompilationUnit;
        let cu = CompilationUnit::build_for(
            "oo::class create Foo {}\nset l [list [Foo new] [Foo new]]\nlassign $l a b",
            &registry(),
            false,
        );
        let a = type_of(&cu, "::top", "a");
        assert_eq!(a.tcl_type(), Some(TclType::Object), "{a}");
        assert_eq!(a.class_name(), Some("::Foo"), "{a}");
        let b = type_of(&cu, "::top", "b");
        assert_eq!(b.class_name(), Some("::Foo"), "{b}");
    }

    /// FP-SH-17 parity: `lassign` targets from a *pure-literal* list stay
    /// Overdefined — no shape claim is defensible for value-dependent
    /// conversion checks.
    #[test]
    fn lassign_of_literal_list_targets_stay_overdefined() {
        use crate::compilation_unit::CompilationUnit;
        let cu = CompilationUnit::build_for(
            "set point [list 1 2 3]\nlassign $point x y z",
            &registry(),
            false,
        );
        let x = type_of(&cu, "::top", "x");
        assert_eq!(x.kind(), TypeKind::Overdefined, "{x}");
    }

    /// A `lassign` target past the container's arity receives the empty
    /// string the command pads with.
    #[test]
    fn lassign_past_arity_is_empty_string() {
        use crate::compilation_unit::CompilationUnit;
        let cu = CompilationUnit::build_for(
            "set l [list [expr {1+1}]]\nlassign $l a b",
            &registry(),
            false,
        );
        let b = type_of(&cu, "::top", "b");
        assert_eq!(b.tcl_type(), Some(TclType::String), "{b}");
    }

    /// `dict create` of constructed objects → `Dict<OBJECT(C)*>`; `dict get`
    /// resolves the element class (the old object retrieval, generalised).
    #[test]
    fn dict_create_and_get_track_object_values() {
        use crate::compilation_unit::CompilationUnit;
        let cu = CompilationUnit::build_for(
            "oo::class create Pin {}\nset pins [dict create p1 [Pin new] p2 [Pin new]]\nset p [dict get $pins p1]",
            &registry(),
            false,
        );
        let pins = type_of(&cu, "::top", "pins");
        assert_eq!(pins.element_class(), Some("::Pin"), "{pins}");
        let p = type_of(&cu, "::top", "p");
        assert_eq!(p.class_name(), Some("::Pin"), "{p}");
    }

    /// `lappend var [C new]` evolves the variable's elements — the old
    /// `collection_element_class` behaviour through the registry's
    /// `VarElementsEffect`, aliased spellings included.
    #[test]
    fn lappend_object_evolves_element_class_through_rename() {
        use crate::compilation_unit::CompilationUnit;
        let cu = CompilationUnit::build_for(
            "oo::class create Foo {}\nset acc [list]\nlappend acc [Foo new]\nlappend acc [Foo new]",
            &registry(),
            false,
        );
        let acc = type_of(&cu, "::top", "acc");
        assert_eq!(acc.tcl_type(), Some(TclType::List), "{acc}");
        assert_eq!(acc.element_class(), Some("::Foo"), "{acc}");
    }

    /// A `foreach` element var over a tracked homogeneous list takes the
    /// element shape at its def (the loop-header phi separately joins the
    /// live-in as Overdefined, by the conditionally-assigned rule).
    #[test]
    fn foreach_var_takes_uniform_element_shape() {
        use crate::compilation_unit::CompilationUnit;
        let cu = CompilationUnit::build_for(
            "oo::class create Foo {}\nset l [list [Foo new] [Foo new]]\nforeach o $l { puts $o }",
            &registry(),
            false,
        );
        let fu = &cu.top_level;
        let has_object_def = fu.types.iter().any(|((sym, ver), t)| {
            *ver > 0 && fu.ssa.var_name(*sym) == "o" && t.class_name() == Some("::Foo")
        });
        assert!(
            has_object_def,
            "some version of 'o' must carry the element class: {:?}",
            fu.types
        );
    }

    /// `lsearch -all` is not a guaranteed list, but a `foreach` over it only
    /// sees the int indices it builds (#2575); `-inline` hands back the
    /// caller's elements.
    #[test]
    fn foreach_over_lsearch_all_types_the_element_int() {
        use crate::compilation_unit::CompilationUnit;
        let element_types = |src: &str| -> Vec<Option<TclType>> {
            let cu = CompilationUnit::build_for(src, &registry(), false);
            let fu = cu.function("::f").unwrap();
            fu.types
                .iter()
                .filter(|((sym, ver), _)| *ver > 0 && fu.ssa.var_name(*sym) == "i")
                .map(|(_, t)| t.tcl_type())
                .collect()
        };
        let all = element_types("proc f {l} { foreach i [lsearch -all $l x*] { puts $i } }");
        assert!(all.contains(&Some(TclType::Int)), "{all:?}");
        let inline =
            element_types("proc f {l} { foreach i [lsearch -all -inline $l x*] { puts $i } }");
        assert!(!inline.contains(&Some(TclType::Int)), "{inline:?}");
    }

    /// constant-keyed array elements are independent variables — each
    /// carries its own type ("array elements behave as independent
    /// scalars"), and the conflated base claims nothing.
    #[test]
    fn array_elements_type_independently() {
        let cu = crate::compilation_unit::CompilationUnit::build_for(
            "proc f {} {\n    set arr(a) 5\n    set arr(b) \"hello world\"\n    return $arr(a)\n}",
            &tcl_registry::CommandRegistry::build_default(),
            false,
        );
        let fu = cu.function("::f").unwrap();
        let type_of = |name: &str| -> Vec<Option<TclType>> {
            fu.types
                .iter()
                .filter(|((sym, ver), _)| *ver > 0 && fu.ssa.var_name(*sym) == name)
                .map(|(_, t)| t.tcl_type())
                .collect()
        };
        assert!(
            type_of("arr(a)").iter().all(|t| *t == Some(TclType::Int)),
            "arr(a) is INT in every version: {:?}",
            fu.types
        );
        assert!(
            type_of("arr(b)")
                .iter()
                .all(|t| *t == Some(TclType::String)),
            "arr(b) is STRING independently: {:?}",
            fu.types
        );
        assert!(
            type_of("arr").iter().all(Option::is_none),
            "the base symbol claims no value type: {:?}",
            fu.types
        );
    }

    /// a dynamic-key write is a may-write over every known element —
    /// the element's type JOINS with the written type (INT ⊔ INT stays
    /// INT; INT ⊔ STRING widens) instead of trusting either side.
    #[test]
    fn dynamic_key_write_joins_element_types() {
        let cu = crate::compilation_unit::CompilationUnit::build_for(
            "proc f {k} {\n    set a(x) 5\n    set a($k) 9\n    return $a(x)\n}",
            &tcl_registry::CommandRegistry::build_default(),
            false,
        );
        let fu = cu.function("::f").unwrap();
        let final_is_int = fu.types.iter().any(|((sym, ver), t)| {
            *ver == 2 && fu.ssa.var_name(*sym) == "a(x)" && t.tcl_type() == Some(TclType::Int)
        });
        assert!(
            final_is_int,
            "INT ⊔ INT across the may-write stays INT: {:?}",
            fu.types
        );

        let cu = crate::compilation_unit::CompilationUnit::build_for(
            "proc g {k} {\n    set a(x) 5\n    set a($k) \"s t\"\n    return $a(x)\n}",
            &tcl_registry::CommandRegistry::build_default(),
            false,
        );
        let fu = cu.function("::g").unwrap();
        let widened = fu.types.iter().any(|((sym, ver), t)| {
            *ver == 2 && fu.ssa.var_name(*sym) == "a(x)" && t.tcl_type() == Some(TclType::Int)
        });
        assert!(
            !widened,
            "INT ⊔ STRING must not stay a single INT claim: {:?}",
            fu.types
        );
    }

    /// Dict-value semantics, verified on tclsh 8.6/9.0:
    /// a multi-key `dict set` stores a *dict* under the first key; `dict
    /// lappend` stores a *list*; `dict append` concatenates (intreps do
    /// not survive), with only object dispatch-identity flowing.
    #[test]
    fn dict_value_effects_match_oracle() {
        let reg = tcl_registry::CommandRegistry::build_default();
        let elements_of = |src: &str, qname: &str, var: &str| -> Vec<Option<TclType>> {
            let cu = crate::compilation_unit::CompilationUnit::build_for(src, &reg, false);
            let fu = cu.function(qname).unwrap();
            fu.types
                .iter()
                .filter(|((sym, ver), _)| *ver > 0 && fu.ssa.var_name(*sym) == var)
                .map(|(_, t)| {
                    t.elements()
                        .and_then(Elements::uniform_shape)
                        .map(|s| s.coarse())
                })
                .collect()
        };
        // Multi-key set: the top-level value is a DICT, never the leaf shape.
        let multi = elements_of(
            "proc f {} {\n    set d {}\n    dict set d outer inner [expr {1}]\n    return $d\n}",
            "::f",
            "d",
        );
        assert!(
            multi.iter().flatten().all(|t| *t == TclType::Dict),
            "multi-key dict set stores a nested dict: {multi:?}"
        );
        // Single-key set keeps the leaf's shape.
        let single = elements_of(
            "proc f {} {\n    set d {}\n    dict set d k [expr {1}]\n    return $d\n}",
            "::f",
            "d",
        );
        assert!(
            single
                .iter()
                .any(|t| matches!(t, Some(TclType::Int | TclType::Numeric))),
            "single-key dict set keeps the leaf shape: {single:?}"
        );
        // lappend: the value is a LIST (elements unknown — the prior scalar
        // becomes element 0).
        let lap = elements_of(
            "proc f {} {\n    set d {}\n    dict lappend d k [expr {1}]\n    return $d\n}",
            "::f",
            "d",
        );
        assert!(
            lap.iter().flatten().all(|t| *t == TclType::List),
            "dict lappend listifies the value: {lap:?}"
        );
        // append: concatenation — a numeric argument's intrep must NOT
        // become the value's element fact.
        let app = elements_of(
            "proc f {} {\n    set d {}\n    dict append d k [expr {1}]\n    return $d\n}",
            "::f",
            "d",
        );
        assert!(
            !app.iter()
                .flatten()
                .any(|t| matches!(t, TclType::Int | TclType::Numeric)),
            "dict append must not claim a numeric value intrep: {app:?}"
        );
    }

    /// Bignum literals classify on the tower: a beyond-wide decimal is
    /// `Bignum` (coarse `Int`), never wrapped and never `String`.
    #[test]
    fn bignum_literal_classifies_on_the_tower() {
        assert_eq!(
            literal_type("18446744073709551616", NumberSyntax::Tcl90).single_shape(),
            Some(&TypeShape::Bignum)
        );
        assert_eq!(
            literal_type("0xFFFFFFFFFFFFFFFF", NumberSyntax::Tcl90).single_shape(),
            Some(&TypeShape::Bignum)
        );
        assert_eq!(
            literal_type("5", NumberSyntax::Tcl90).single_shape(),
            Some(&TypeShape::Int)
        );
        assert_eq!(
            literal_type("-9223372036854775808", NumberSyntax::Tcl90).single_shape(),
            Some(&TypeShape::Int),
            "i64::MIN still fits a wide"
        );
    }
}
