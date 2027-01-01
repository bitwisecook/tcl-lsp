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

//! Tcl expression evaluator (compile-time constant folding).
//!
//! The **tree-walk is shared** with the runtime: [`eval_tcl_expr`] drives the
//! one [`tcl_syntax::expr::eval()`] over the AST and supplies this const-folder's
//! value ops via [`FoldOps`] (an `ExprOps` impl) — the same way the lexer/parser
//! are shared. Only the value-type-specific bits (the `i64`/`f64`/`Str`
//! [`FoldValue`], the operator helpers below, env-var resolution) live here.
//! `None` means "can't fold" — a variable not in the environment, a command
//! substitution, a domain error, or a value past a wide — and callers fall
//! through to the runtime form.
//!
//! Semantics follow C Tcl 9.0.2 (`tclExecute.c`, `tclBasic.c`):
//!
//! - Integer division floors toward negative infinity.
//! - Integer modulo: sign follows divisor.
//! - Exponentiation: special rules for `|base| ≤ 1` and negative
//!   exponents.
//! - Comparisons always return `Int(0)` or `Int(1)`; `eq`/`ne`/`lt`… compare the
//!   operands' raw text (so `5.00 eq 5.0` → 0).
//! - `round()` ties away from zero (not banker's round-half-to-even rounding).
//!
//! The iRules
//! word operators (`contains`/`starts_with`/`matches_glob`/`matches_regex`/
//! `equals`) fold via [`tcl_syntax::expr::ExprOps::binary_other`]; an operator
//! the target release's `expr` lacks (`**`, `in`, `ni` before 8.5, the F5
//! core included) folds nothing ([`operators_in_release`]).

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::many_single_char_names
)]

use std::collections::HashMap;

use tcl_dialect::{NumberSpelling, NumberSyntax, StringCharacterModel};
use tcl_registry::value_transfer::{
    AnalysisInputs, Axis, Budget, BudgetLimit, CompletionOutcome, DeclineReason, DomainFact,
    EvalAnswer, EvaluationState, ExactValue, ExactValueOrUnavailable, Existence, FactDomain,
    FactView, NumericValue, RepresentationEvidence, WrittenPlace,
};

use crate::expr_ast::{BinOp, ExprNode, UnaryOp};

/// Result of evaluating a constant Tcl expression.
#[derive(Debug, Clone, PartialEq)]
pub enum TclValue {
    /// Integer value that fits a wide (Tcl booleans are `Int(0)` / `Int(1)`).
    Int(i64),
    /// IEEE-754 double.
    Float(f64),
    /// Integer beyond a wide — the bignum rung of the numeric tower. Folded
    /// exactly (`expr {2**64}` → `18446744073709551616`), mirroring the VM's
    /// `num-bigint` tower and C Tcl's seamless wide→bignum promotion; a
    /// bignum result that fits a wide is always demoted back to `Int`
    /// (`$big - $big` → `Int(0)`), so `Big` is canonical: only ever
    /// beyond-`i64` magnitudes.
    Big(num_bigint::BigInt),
}

impl TclValue {
    /// Wrap an arbitrary-precision integer, demoting to a wide when it fits
    /// (the canonical form — mirrors the VM's `big_value` and C Tcl's
    /// `mp_int` narrowing).
    #[must_use]
    pub fn from_big(value: num_bigint::BigInt) -> Self {
        use num_traits::ToPrimitive;
        value.to_i64().map_or(Self::Big(value), Self::Int)
    }

    /// Return the raw float representation (converting integer → float
    /// when necessary). Used by arithmetic that promotes mixed operands.
    /// A bignum converts with the same precision loss (to ±∞ past the
    /// double range) as C Tcl's `Tcl_GetDoubleFromObj` on a bignum.
    #[must_use]
    pub fn as_f64(&self) -> f64 {
        use num_traits::ToPrimitive;
        match self {
            Self::Int(i) => *i as f64,
            Self::Float(f) => *f,
            Self::Big(b) => b.to_f64().unwrap_or(f64::NAN),
        }
    }

    /// True when the value is non-zero (Tcl truthiness).
    #[must_use]
    pub fn is_truthy(&self) -> bool {
        use num_traits::Zero;
        match self {
            Self::Int(i) => *i != 0,
            Self::Float(f) => *f != 0.0,
            Self::Big(b) => !b.is_zero(),
        }
    }

    /// The exact arbitrary-precision view of an integer value (`None` for a
    /// float) — the promotion step of the integer arithmetic path.
    fn to_bigint(&self) -> Option<num_bigint::BigInt> {
        match self {
            Self::Int(i) => Some(num_bigint::BigInt::from(*i)),
            Self::Big(b) => Some(b.clone()),
            Self::Float(_) => None,
        }
    }
}

/// Environment value kind — what callers can bind a variable to.
#[derive(Debug, Clone)]
pub enum EnvValue {
    /// Integer binding.
    Int(i64),
    /// Float binding.
    Float(f64),
    /// String binding — decoded as a literal on read.
    Str(String),
}

/// Variable environment for evaluation.
pub type Env = HashMap<String, EnvValue>;

// Public API

/// Evaluate an expression AST against `env`. Returns `None` when the
/// expression depends on runtime state or triggers a domain error.
///
/// The tree-walk is the **shared** [`tcl_syntax::expr::eval()`] (the same one the
/// runtime evaluates with); this const-folder supplies only its value ops via
/// [`FoldOps`]. A `None` result means "can't fold".
#[must_use]
pub fn eval_tcl_expr(node: &ExprNode, env: &Env) -> Option<TclValue> {
    // No dialect context: decline the iRules word-operator fold rather than
    // assume plain Tcl (safe — see `FoldOps::is_irules`).
    eval_with_config(node, env, FoldPolicy::from_octal(None), None, true)
}

/// Like [`eval_tcl_expr`] but resolves the *dialect* so a leading-zero decimal
/// (`08`, `010`) is classified correctly in `==`/`!=`/`<`/… comparisons:
/// octal in Tcl 8.x (`08`/`09` invalid → string; `010` → 8), decimal in
/// Tcl 9.0 (`08` → 8, `010` → 10). All non-9.x dialects (tcl8.4/8.5/8.6,
/// f5-irules ≈ 8.4, f5-iapps ≈ 8.5/8.6, EDA) use the 8.x octal rule.
///
/// The dialect also bounds the math functions that fold: `min`/`max` (8.5) or
/// an `is*` classification (9.0) used in an older core folds nothing, since
/// the `::tcl::mathfunc::*` command it would call does not exist there.
#[must_use]
pub fn eval_tcl_expr_in_dialect(
    node: &ExprNode,
    env: &Env,
    dialect: &'static tcl_dialect::DialectProfile,
) -> Option<TclValue> {
    eval_with_config(
        node,
        env,
        FoldPolicy::for_profile(leading_zero_is_octal(dialect), Some(dialect)),
        Some(fold_math_ceiling(dialect)),
        widens_past_a_wide(Some(dialect)),
    )
}

/// Like [`eval_tcl_expr`] but takes the leading-zero octal policy directly:
/// `Some(true)` = tcl8.x octal rule, `Some(false)` = tcl9.0 decimal rule,
/// `None` = decline to fold dialect-ambiguous leading-zero operands. Callers
/// that hold a `CommandRegistry` rather than a dialect string derive the flag
/// via `CommandRegistry::leading_zero_is_octal`.
///
/// Without a dialect the math-function set is unbounded (any known function
/// folds) — the caller has already decided the octal policy but not the
/// version tier, so this path never over-restricts.
#[must_use]
pub fn eval_tcl_expr_with_octal(
    node: &ExprNode,
    env: &Env,
    octal: Option<bool>,
) -> Option<TclValue> {
    // The caller has resolved the octal policy but not a dialect string, so
    // (as with `eval_tcl_expr`) decline the iRules word-operator fold rather
    // than assume plain Tcl.
    eval_with_config(node, env, FoldPolicy::from_octal(octal), None, true)
}

/// Like [`eval_tcl_expr_with_octal`] but for the (more common) optimiser call
/// sites that already have both an `octal` policy and a resolved dialect
/// profile in scope — so, unlike `eval_tcl_expr_with_octal`'s plain
/// `None`-profile callers, these can resolve [`FoldOps::is_irules`] precisely
/// instead of defaulting it to declined.  A profile used only for
/// `leading_zero_is_octal` and never to gate the iRules word-operator fold
/// leaves that fold silently off.
#[must_use]
pub fn eval_tcl_expr_with_octal_and_dialect(
    node: &ExprNode,
    env: &Env,
    octal: Option<bool>,
    profile: Option<&'static tcl_dialect::DialectProfile>,
) -> Option<TclValue> {
    eval_tcl_expr_with_policy(node, env, FoldPolicy::for_profile(octal, profile))
}

/// The dialect-derived facts a constant fold needs: the leading-zero octal
/// rule, and whether the dialect's `expr` grammar carries the iRules word
/// operators (`contains`, `starts_with`, `equals`, …).
///
/// Bundled into one `Copy` value rather than threaded as two parallel
/// parameters, because the passes that need it — SCCP, the static-loop
/// simulator — already carry `octal` through a long chain of helpers, several
/// of which sit on the `clippy::too_many_arguments` ceiling.  Adding a
/// further dialect fact then means extending this struct in one place instead
/// of every signature on the chain.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FoldPolicy {
    /// Leading-zero octal policy: `Some(true)` = the 8.x octal rule,
    /// `Some(false)` = the 9.0 decimal rule, `None` = decline to fold a
    /// dialect-ambiguous leading-zero operand.
    pub octal: Option<bool>,
    /// The active dialect's profile, for the passes that re-parse a nested
    /// `[expr …]` while folding: the parse must use the same grammar the
    /// document was lexed under, never the ambient one.
    pub dialect: Option<&'static tcl_dialect::DialectProfile>,
    /// Whether the active dialect's `expr` grammar has the iRules word
    /// operators.  `false` (the default) declines that fold, which is always
    /// safe — see [`FoldOps::is_irules`].
    pub is_irules: bool,
    /// What the active dialect counts as a string character: `Some(model)`
    /// folds character counts under that model, `None` declines a fold whose
    /// answer the Tcl 8 and Tcl 9 models disagree on — the same
    /// dialect-ambiguity rule as [`Self::octal`].
    pub characters: Option<StringCharacterModel>,
    /// Which numeric literal forms the active dialect accepts: `Some(syntax)`
    /// parses operands under it, `None` falls back to the 9.0 grammar for a
    /// caller that knows no dialect.
    ///
    /// Distinct from [`Self::octal`], which is only the leading-zero rule:
    /// this also decides whether `0b`/`0o` exist at all (8.5+), whether `0d`
    /// does (9.0+), and whether `_` separators do (9.0+) — so folding `0o17`
    /// for an 8.4 target correctly yields nothing.
    pub numbers: Option<NumberSyntax>,
    /// The active dialect's word-value rules — how a word-shaped list of this
    /// document divides, and whether a braced `\<newline>` folds.  Carried
    /// beside the numeral axis for the same reason: a fold that re-splits a
    /// literal list must split it the way the document's own list parser
    /// does.  Defaults to C Tcl for a caller with no dialect.
    pub word_rules: tcl_syntax::word_rules::WordValueRules,
}

impl FoldPolicy {
    /// The numeral grammar this policy reads operands under: the dialect's,
    /// or for a caller that names none, the one its leading-zero rule
    /// implies (the 8.x octal rule, 8.5's grammar; anything else, 9.0's).
    #[must_use]
    pub fn numbers_or_inferred(self) -> NumberSyntax {
        self.numbers.unwrap_or(if self.octal == Some(true) {
            NumberSyntax::Tcl85
        } else {
            NumberSyntax::default()
        })
    }

    /// How the target spells a number it computes: under
    /// [`Self::numbers_or_inferred`], for the release the dialect runs.
    #[must_use]
    pub fn spelling(self) -> NumberSpelling {
        NumberSpelling::of(
            self.numbers_or_inferred(),
            self.dialect
                .and_then(tcl_dialect::DialectProfile::runtime_version),
        )
    }

    /// The policy for an explicit octal rule with no known dialect — the
    /// iRules word operators are declined.
    #[must_use]
    pub const fn from_octal(octal: Option<bool>) -> Self {
        Self {
            dialect: None,
            octal,
            is_irules: false,
            characters: None,
            numbers: None,
            word_rules: tcl_syntax::word_rules::WordValueRules::TCL,
        }
    }

    /// The policy for an octal rule plus a resolved profile. Name parsing and
    /// alias handling happen before this point, so every fact comes from one
    /// canonical profile.
    #[must_use]
    pub fn for_profile(
        octal: Option<bool>,
        profile: Option<&'static tcl_dialect::DialectProfile>,
    ) -> Self {
        Self {
            octal,
            dialect: profile,
            is_irules: profile.is_some_and(tcl_dialect::DialectProfile::is_irules),
            characters: profile.and_then(tcl_dialect::DialectProfile::character_model),
            numbers: profile.map(|p| NumberSyntax::of_profile(Some(p))),
            word_rules: tcl_syntax::word_rules::WordValueRules::of_profile(profile),
        }
    }

    /// The policy a registry's own dialect profile implies — both facts from
    /// the one source of truth, for the pipeline entry points that hold a
    /// registry rather than a dialect string.
    #[must_use]
    pub fn from_registry(registry: &tcl_registry::CommandRegistry) -> Self {
        Self {
            octal: registry.octal_fold_policy(),
            dialect: registry.profile(),
            is_irules: registry
                .profile()
                .is_some_and(tcl_dialect::DialectProfile::is_irules),
            characters: registry.character_model(),
            numbers: Some(registry.numbers()),
            word_rules: tcl_syntax::word_rules::WordValueRules::of_profile(registry.profile()),
        }
    }

    /// The policy of each release a profile that names none stands for
    /// ([`tcl_dialect::DialectProfile::release_ladder`]), or `None` when the
    /// policy's own semantics decide.
    fn per_release(self) -> Option<[Self; 5]> {
        let ladder = self.dialect?.release_ladder()?;
        Some(ladder.map(|release| Self::for_profile(leading_zero_is_octal(release), Some(release))))
    }
}

/// The answer every release's policy gives, by `evaluate`: one that is not
/// the same under all of them is no answer (#2431).
fn unanimous<T: PartialEq>(
    policies: [FoldPolicy; 5],
    mut evaluate: impl FnMut(FoldPolicy) -> Option<T>,
) -> Option<T> {
    let mut answers = policies.into_iter().map(&mut evaluate);
    let first = answers.next()??;
    for answer in answers {
        if answer? != first {
            return None;
        }
    }
    Some(first)
}

/// Evaluate `node` under a bundled [`FoldPolicy`] — the entry point for
/// passes that thread the policy rather than the raw octal flag.
#[must_use]
pub fn eval_tcl_expr_with_policy(
    node: &ExprNode,
    env: &Env,
    policy: FoldPolicy,
) -> Option<TclValue> {
    eval_with_config(
        node,
        env,
        policy,
        policy.dialect.map(fold_math_ceiling),
        widens_past_a_wide(policy.dialect),
    )
}

/// Evaluate an expression under `env` to an integer: `Some(int)` when the
/// result folds to an integer or an integer-valued float, `None` otherwise.
/// A boolean answers 0 or 1.
#[must_use]
pub fn evaluate_expr_with_constants(expr: &ExprNode, env: &Env, policy: FoldPolicy) -> Option<i64> {
    match eval_tcl_expr_with_policy(expr, env, policy)? {
        TclValue::Int(i) => Some(i),
        // A beyond-wide value is pathological here — decline rather than
        // saturate.
        TclValue::Big(_) => None,
        TclValue::Float(f) => {
            if !f.is_finite() || f.fract() != 0.0 {
                return None;
            }
            // Finite integral float: saturate to the `i64` range.
            Some(saturating_f64_to_i64(f))
        }
    }
}

/// Convert a finite, integer-valued `f64` to `i64`, saturating to
/// `i64::MIN` / `i64::MAX` when the value is out of range.
///
/// Avoids a lossy `as` cast: the value is rendered to its exact integer
/// decimal (`f` is integral by contract) and parsed. Out-of-range
/// magnitudes fail to parse and saturate by sign, as an `f as i64` cast
/// does.
fn saturating_f64_to_i64(f: f64) -> i64 {
    // `+ 0.0` normalises `-0.0` to `0.0` so it renders/parses as `0`, as an
    // `as i64` cast does.
    match format!("{:.0}", f + 0.0).parse::<i64>() {
        Ok(i) => i,
        Err(_) if f.is_sign_negative() => i64::MIN,
        Err(_) => i64::MAX,
    }
}

/// Whether `profile`'s target widens an integer past a wide and reads an
/// infinity as a value: from 8.5, and for a caller that names no dialect
/// (read as 9.0). An 8.4 runtime computes something else — `1 << 70` wraps
/// to 0, `1e308 * 10` raises `floating-point value too large to represent`
/// (tclsh 8.4) — and a profile whose runtime names no release cannot say
/// which, so under either no such operand or result folds.
pub(crate) fn widens_past_a_wide(profile: Option<&tcl_dialect::DialectProfile>) -> bool {
    profile.is_none_or(|profile| {
        profile
            .runtime_base
            .is_some_and(|release| release >= tcl_dialect::TclVersion::V8_5)
    })
}

/// Whether `value` is past the wide tower under the grammar: a beyond-wide
/// integer, an infinity, or a double spelling outside the double range
/// (`1e-400`, `4.9e-324`), as an operand or a result — what a target that
/// does not widen ([`widens_past_a_wide`]) computes differently. tclsh 8.4
/// raises `ARITH OVERFLOW` / `UNDERFLOW` on such a literal where 8.5 onward
/// read the rounded value.
fn past_the_wide_tower(value: &FoldValue, octal: Option<bool>, numbers: NumberSyntax) -> bool {
    match value {
        FoldValue::Big(_) => true,
        FoldValue::Float(f) => f.is_infinite(),
        FoldValue::Int(_) => false,
        FoldValue::Str(text) => match strict_number_for_dialect(value, octal, numbers) {
            Some(TclValue::Big(_)) => true,
            Some(TclValue::Float(f)) => {
                f.is_infinite() || tcl_syntax::number::is_out_of_range_double(text, numbers)
            }
            Some(TclValue::Int(_)) | None => false,
        },
    }
}

/// Parse one Tcl expression arithmetic operand as an integer under `policy`.
///
/// Unlike evaluating a standalone literal expression and converting its final
/// string result, this applies the dialect's operand coercion directly. That
/// distinction is observable for a bare leading-zero spelling (`010` is octal
/// 8 in Tcl 8.x and decimal 10 in Tcl 9.x). Floating-point values and invalid
/// integer spellings return `None`; beyond-wide values remain
/// [`TclValue::Big`] so native-width proofs can decline without truncation.
#[must_use]
pub fn parse_integer_operand_with_policy(text: &str, policy: FoldPolicy) -> Option<TclValue> {
    // `ParseBoolean` matches a word untrimmed (`"yes "` is no boolean); only
    // the numeric reading skips surrounding whitespace.
    if let Some(value) = tcl_syntax::boolean::parse_boolean_word(text) {
        return Some(TclValue::Int(i64::from(value)));
    }
    match strict_number_for_dialect(
        &FoldValue::Str(text.trim().to_owned()),
        policy.octal,
        policy.numbers.unwrap_or_default(),
    )? {
        value @ (TclValue::Int(_) | TclValue::Big(_)) => Some(value),
        TclValue::Float(_) => None,
    }
}

/// Whether the dialect's *runtime* reads a bare leading-zero integer as
/// octal, from the dialect profile's runtime base: `Some(true)` for the 8.x
/// runtimes (the F5 and EDA shells included), `Some(false)` for 9.x
/// runtimes (TIP 114/472 dropped the rule — `bpf` embeds Tcl 9.0, D7), and
/// `None` — abstain rather than guess — for a profile with no Tcl runtime
/// (`f5-bigip`) or an unknown dialect string (the permissive fallback,
/// design doc §11.1).
#[must_use]
pub fn leading_zero_is_octal(profile: &tcl_dialect::DialectProfile) -> Option<bool> {
    profile.leading_zero_is_octal.as_bool()
}

/// The newest `expr` math-function release available in `dialect`, or `None`
/// when the dialect has no expr-grammar base (don't restrict).
///
/// The dialect-name-keyed form of
/// [`tcl_registry::mathfunc::expr_grammar_ceiling`], which owns the mapping —
/// the registry is where mathfunc facts live, so the const-folder, the
/// availability diagnostic, and the LSP's hover/completion all read one
/// table.
#[must_use]
pub fn math_func_ceiling_for_dialect(
    dialect: &'static tcl_dialect::DialectProfile,
) -> Option<tcl_syntax::expr::mathfunc::MathFuncSince> {
    tcl_registry::mathfunc::expr_grammar_ceiling(dialect)
}

/// The newest math function a fold under `profile` may call: the profile's
/// own ceiling, or 8.4's set for a profile that names no release, because
/// only a function every modelled release has answers alike on all of them
/// (tclsh 8.4 raises `unknown math function "min"`). Unlike
/// [`math_func_ceiling_for_dialect`], which leaves such a profile unbounded
/// so the availability diagnostic never flags a function one of its
/// releases has.
#[must_use]
pub(crate) fn fold_math_ceiling(
    profile: &'static tcl_dialect::DialectProfile,
) -> tcl_syntax::expr::mathfunc::MathFuncSince {
    math_func_ceiling_for_dialect(profile)
        .unwrap_or(tcl_syntax::expr::mathfunc::MathFuncSince::Tcl84)
}

/// Whether `name` is a genuine built-in `expr` math function (`sin`, `max`,
/// …) available under `dialect` — a real name in
/// [`tcl_syntax::expr::mathfunc`] whose introducing release is at or before
/// [`math_func_ceiling_for_dialect`]'s ceiling for this dialect.  Free
/// function (rather than an `Analyser` method) so both the W123
/// unresolved-command check and the cross-namespace invocation resettlement
/// (`finalise_invocation_resolutions`, which runs after `self.result` is
/// borrowed mutably and so cannot call back through `&self`) share one
/// answer without either duplicating the other's logic.  Delegates to
/// [`tcl_registry::mathfunc::available_in_expr`].
#[must_use]
pub fn is_known_mathfunc_in_dialect(
    name: &str,
    dialect: &'static tcl_dialect::DialectProfile,
) -> bool {
    tcl_registry::mathfunc::available_in_expr(name, dialect)
}

/// Whether `dialect` exposes math functions as literal `::tcl::mathfunc::*`
/// **commands** — TIP 232's own wrapper mechanism, landed in 8.5 alongside
/// `bool`/`entier`/`isqrt`/`min`/`max` (see
/// [`tcl_syntax::expr::mathfunc::MathFuncSince::Tcl85`]'s doc comment). This
/// is a coarser, single fact than [`is_known_mathfunc_in_dialect`]: it does
/// not vary per function name, because every wrapper command — even one
/// backing an 8.4-vintage function like `sin` — only exists from 8.5
/// onward. An 8.4-based dialect supports `expr {sin(1)}` (the internal
/// expr-grammar dispatch predates TIP 232) but not a bareword
/// `::tcl::mathfunc::sin 1` call (the command itself does not exist there) —
/// [`crate::analyser::diagnostics::unresolved`]'s W123 check uses this to
/// keep an *ordinary* call that happens to resolve to a `tcl::mathfunc`-
/// shaped qualified name from being waved through by the `expr`
/// function-call shortcut, which only reflects the first, narrower fact.
/// Delegates to [`tcl_registry::mathfunc::command_wrappers_available`].
#[must_use]
pub fn mathfunc_command_wrappers_available_in_dialect(
    dialect: &'static tcl_dialect::DialectProfile,
) -> bool {
    tcl_registry::mathfunc::command_wrappers_available(dialect)
}

/// Whether every operator in `node` is one the release `policy` names has
/// ([`tcl_registry::expr_surface::validate_operators`]): tclsh 8.4.20
/// rejects `2**3` as a syntax error and `1 in {1 2}` as a bareword, and
/// 8.4 to 8.6 reject `lt`/`le`/`gt`/`ge`, so the program raises and no
/// fold may give it a value. A policy naming no dialect admits them all.
fn operators_in_release(node: &ExprNode, policy: FoldPolicy) -> bool {
    policy
        .dialect
        .is_none_or(|profile| tcl_registry::expr_surface::validate_operators(profile, node).is_ok())
}

fn eval_with_config(
    node: &ExprNode,
    env: &Env,
    policy: FoldPolicy,
    math_since: Option<tcl_syntax::expr::mathfunc::MathFuncSince>,
    widens: bool,
) -> Option<TclValue> {
    if let Some(policies) = policy.per_release() {
        return unanimous(policies, |release| {
            let profile = release.dialect?;
            eval_under(
                node,
                env,
                release,
                Some(fold_math_ceiling(profile)),
                widens_past_a_wide(Some(profile)),
            )
        });
    }
    eval_under(node, env, policy, math_since, widens)
}

fn eval_under(
    node: &ExprNode,
    env: &Env,
    policy: FoldPolicy,
    math_since: Option<tcl_syntax::expr::mathfunc::MathFuncSince>,
    widens: bool,
) -> Option<TclValue> {
    let mut ops = FoldOps {
        env,
        declined: None,
        tower: if widens { Tower::Widens } else { Tower::Wide },
        octal: policy.octal,
        numbers: policy.numbers_or_inferred(),
        spelling: policy.spelling(),
        math_since,
        is_irules: policy.is_irules,
        word_rules: policy.word_rules,
    };
    if !operators_in_release(node, policy) || keeps_a_grouped_spelling(node) {
        return None;
    }
    // The final value must reduce to a number (a bare string like `expr {"x"}`
    // doesn't fold) — `to_number` maps a `Str` result through `parse_literal`.
    let result = tcl_syntax::expr::eval(node, &mut ops).ok()?;
    if ops.declined.is_some() || ops.tower == Tower::Breached || ops.beyond_tower(&result) {
        // A comparison hit a leading-zero operand whose octal-vs-decimal
        // reading is dialect-dependent and the dialect is unknown, or a
        // comparison the platform decides, or an operand or result past a
        // tower the target does not widen to — decline to fold rather than
        // pick one.
        return None;
    }
    result.to_number(ops.numbers)
}

// FoldOps — the const-folder's value ops for the shared expr walk

/// A const-fold value. `Str` keeps the operand's **raw text** and is parsed
/// lazily per context (numeric ops via [`parse_literal`]; string ops use it
/// verbatim) — exactly the `eval`-vs-`eval_as_string` split, so the raw-text
/// string-compare behaviour (`5.00 eq 5.0` → 0) is preserved.
#[derive(Clone)]
pub(crate) enum FoldValue {
    Int(i64),
    Big(num_bigint::BigInt),
    Float(f64),
    Str(String),
}

impl FoldValue {
    /// Interpret as a number, or `None` when the text isn't numeric.
    fn to_number(&self, numbers: NumberSyntax) -> Option<TclValue> {
        match self {
            FoldValue::Int(i) => Some(TclValue::Int(*i)),
            FoldValue::Big(b) => Some(TclValue::from_big(b.clone())),
            FoldValue::Float(f) => Some(TclValue::Float(*f)),
            FoldValue::Str(s) => parse_literal_in(s, numbers),
        }
    }
    fn from_tcl(v: TclValue) -> FoldValue {
        match v {
            TclValue::Int(i) => FoldValue::Int(i),
            TclValue::Big(b) => FoldValue::Big(b),
            TclValue::Float(f) => FoldValue::Float(f),
        }
    }
}

/// The integer and floating-point tower a constant fold keeps to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tower {
    /// The target widens past a wide integer and reads an infinity as a
    /// value: from 8.5, or no dialect named.
    Widens,
    /// It does not — an 8.4 runtime, or a profile naming no release — so an
    /// operand or result past a wide declines.
    Wide,
    /// As [`Self::Wide`], and a comparison met such an operand: the fold
    /// declines once the walk is done.
    Breached,
}

/// The const-folder's [`ExprOps`](tcl_syntax::expr::ExprOps). `Error = ()` is the
/// "can't fold" signal (mapped to the public `Option`); `$var` resolves from the
/// `env`, `[cmd]`/`Raw` are opaque.
struct FoldOps<'a> {
    env: &'a Env,
    /// Why the walk's value is unreliable though every hook answered, so
    /// [`eval_tcl_expr`] declines to fold rather than risk a false I230
    /// unreachable-branch; the first reason stands
    /// ([`Self::decline`]). Three triggers: a leading-zero integer operand
    /// whose octal-vs-decimal reading is dialect-dependent while
    /// [`Self::octal`] is unknown (`ReleaseAmbiguous(NumeralGrammar)`); the
    /// wide-vs-2⁶³-double comparison whose answer is undefined behaviour in
    /// C Tcl, the platform's rather than a release's (see [`numeric_cmp`],
    /// `ReleaseAmbiguous(Platform)`); and a string operation over a number
    /// whose string rep the target's spelling cannot give
    /// ([`Self::text_of`], `Unspellable`).
    declined: Option<DeclineReason>,
    /// The tower the fold keeps to ([`widens_past_a_wide`]): past it, a
    /// beyond-wide or infinite operand or result folds nothing
    /// ([`Self::beyond_tower`]). The analysis services gate the tower
    /// themselves, with its decline reason, so their value ops leave it open.
    tower: Tower,
    /// How a bare leading-zero integer (`08`, `010`) is read in `==`/`!=`/`<`/…
    /// numeric eligibility: `Some(true)` = octal (Tcl 8.x — `08`/`09` invalid →
    /// string, `010` → 8), `Some(false)` = decimal (Tcl 9.0 — `08` → 8,
    /// `010` → 10), `None` = dialect unknown → decline (see [`Self::declined`]).
    octal: Option<bool>,
    /// The release's numeric-literal grammar for reading operands — which radix
    /// prefixes exist and whether `_` separates digits. Broader than
    /// [`Self::octal`], which is only the leading-zero rule.
    numbers: NumberSyntax,
    /// How the target spells a computed number — the string rep a string
    /// operation reads ([`Self::text_of`]).
    spelling: NumberSpelling,
    /// The newest math-function release the active dialect provides.  A call
    /// to a function introduced *after* this tier folds nothing — the
    /// `::tcl::mathfunc::*` command it would dispatch to does not exist in that
    /// core, so the runtime would error rather than produce a constant.
    /// `None` leaves the set unbounded (dialect not resolved).
    math_since: Option<tcl_syntax::expr::mathfunc::MathFuncSince>,
    /// Whether the active dialect is iRules — the only dialect the iRules
    /// word operators (`contains`/`starts_with`/`equals`/`matches_glob`/
    /// `matches_regex`/…) are real in (see [`Self::binary_other`]).
    /// Lexing already gates which operators can appear in the AST at all
    /// (`irules_ops()`), but several call sites into this evaluator (the
    /// optimiser's `parse_expr(text, None)` sites) have no dialect to hand,
    /// so this is a defence-in-depth check at the fold site itself rather
    /// than trusting the lexer gate alone.
    /// `false` — including when the dialect is genuinely unknown — declines
    /// the fold; that is always safe, it just forgoes an optimisation.
    is_irules: bool,
    /// The active dialect's word-value rules — how a list-shaped value
    /// divides.  `in` / `ni` membership and the `llength` folds split a list
    /// here, so they must split it the way the document's own runtime does.
    word_rules: tcl_syntax::word_rules::WordValueRules,
}

/// A comparison operand's numeric classification under the active dialect.
enum Operand {
    /// A definite number (used for a numeric comparison).
    Num(TclValue),
    /// Not a number in this dialect (used for a string comparison).
    Str,
    /// A leading-zero integer whose reading is dialect-dependent and the
    /// dialect is unknown — the whole fold must be declined.
    Ambiguous,
}

/// Classify a comparison operand as [`Operand::Num`] / [`Operand::Str`] /
/// [`Operand::Ambiguous`], applying the dialect's leading-zero rule.
fn classify_operand(value: &FoldValue, octal: Option<bool>, numbers: NumberSyntax) -> Operand {
    let s = match value {
        FoldValue::Int(_) | FoldValue::Big(_) | FoldValue::Float(_) => {
            // Already numeric — `to_number` cannot reach the literal parser
            // here, so the grammar it is given is immaterial.
            return Operand::Num(value.to_number(NumberSyntax::default()).unwrap());
        }
        FoldValue::Str(s) => s.as_str(),
    };
    if is_bare_leading_zero(s) {
        return match octal {
            None => Operand::Ambiguous,
            // 8.x octal: a valid octal (`010`) is a number; an invalid one
            // (`08`/`09`) is not — Tcl treats it as a string.
            Some(true) => parse_octal_literal(s).map_or(Operand::Str, Operand::Num),
            // 9.0 decimal: the shared number grammar already reads it as decimal.
            Some(false) => strict_number(value, numbers).map_or(Operand::Str, Operand::Num),
        };
    }
    strict_number(value, numbers).map_or(Operand::Str, Operand::Num)
}

/// Whether `s` is a bare leading-zero integer (`08`, `-010`) — the only
/// dialect-dependent number form. Excludes `0` alone, `0x`/`0o`/`0b` prefixes
/// (a non-digit follows the `0`), and floats (`0.5`).
fn is_bare_leading_zero(s: &str) -> bool {
    let digits = s.strip_prefix(['+', '-']).unwrap_or(s);
    digits.len() > 1 && digits.starts_with('0') && digits.bytes().all(|b| b.is_ascii_digit())
}

/// Parse a Tcl 8.x octal integer (`010` → 8, `-077` → -63). Returns `None`
/// for an invalid octal (`08`/`09`), which Tcl 8.x treats as a string.
fn parse_octal_literal(s: &str) -> Option<TclValue> {
    let (neg, digits) = match s.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, s.strip_prefix('+').unwrap_or(s)),
    };
    let v = i64::from_str_radix(digits, 8).ok()?;
    Some(TclValue::Int(if neg { -v } else { v }))
}

impl FoldOps<'_> {
    /// `value` as a string operation reads it: a string's own text, a
    /// number's string rep under the target's spelling. A number the
    /// spelling cannot give — a double under a precision the program may
    /// set, an `INT64_MIN` the release prints as `-8` — declines the fold
    /// (`Unspellable`).
    fn text_of(&mut self, value: &FoldValue) -> String {
        let spelled = match value {
            FoldValue::Str(s) => return s.clone(),
            FoldValue::Big(b) => return b.to_string(),
            FoldValue::Int(i) => tcl_syntax::number::spell_wide(*i, self.spelling),
            FoldValue::Float(f) => self
                .spelling
                .doubles()
                .map(|spelling| tcl_syntax::number::format_double_as(*f, spelling)),
        };
        spelled.unwrap_or_else(|| {
            self.decline(DeclineReason::Unspellable);
            String::new()
        })
    }

    /// Record why the fold declines; the first reason stands.
    fn decline(&mut self, reason: DeclineReason) {
        self.declined.get_or_insert(reason);
    }

    /// Whether `value` is past a tower the target does not widen to
    /// ([`Self::tower`]).
    fn beyond_tower(&self, value: &FoldValue) -> bool {
        self.tower != Tower::Widens && past_the_wide_tower(value, self.octal, self.numbers)
    }

    /// `Err` when any of `values` is past the target's tower.
    fn within_tower(&self, values: &[&FoldValue]) -> Result<(), ()> {
        if values.iter().any(|value| self.beyond_tower(value)) {
            return Err(());
        }
        Ok(())
    }

    /// Whether `left % right` is the wide remainder `i64::MIN % -1`: `0` from
    /// 8.5, but a hardware divide trap that kills tclsh 8.4 and jimsh
    /// (`SIGFPE`, measured), so a target that does not widen declines it
    /// rather than fold a value the program never reaches.
    fn is_trapping_wide_remainder(&self, op: BinOp, left: &FoldValue, right: &FoldValue) -> bool {
        let wide =
            |value: &FoldValue| match strict_number_for_dialect(value, self.octal, self.numbers) {
                Some(TclValue::Int(i)) => Some(i),
                _ => None,
            };
        op == BinOp::Mod && wide(left) == Some(i64::MIN) && wide(right) == Some(-1)
    }

    /// Whether `op` shifts by `right` places, none of them in a wide. Jim takes
    /// the count modulo 64: `1 >> 64` is `1` under jimsh 0.82, not `0`.
    fn shifts_past_a_wide(&self, op: BinOp, right: &FoldValue) -> bool {
        matches!(op, BinOp::LShift | BinOp::RShift)
            && !matches!(
                strict_number_for_dialect(right, self.octal, self.numbers),
                Some(TclValue::Int(0..64))
            )
    }

    /// A dialect-only fold has no BIG-IP build to select. Preserve runtime
    /// dispatch for functions measured unavailable on TMM.
    fn math_requires_tmm_release(&self, name: &str) -> bool {
        self.is_irules
            && tcl_registry::f5::evidence::tmm_expression_function_has_unavailable_observation(name)
    }

    /// Run the math function `name` — spelled as the program calls it —
    /// over `args` through the shared dispatcher, the one the runtime
    /// evaluates with; `Err` when it declines.
    fn math_call(&self, name: &str, args: &[FoldValue]) -> Result<FoldValue, ()> {
        use tcl_syntax::expr::mathfunc::{Num, accepts_boolean_operand, dispatch_under};
        // Map `TclValue` → `Num` → result. Every function except `bool`
        // reads its operand as a strict number — `Tcl_GetBoolean` coercion
        // (`true`→1) would let the folder turn an error (`abs(true)`) into
        // a value, so parse strictly unless the function itself accepts
        // boolean words (the registry of that fact is the mathfunc module,
        // not a name check here).
        let boolean_ok = accepts_boolean_operand(name);
        let octal = self.octal;
        let numbers = self.numbers;
        let nums: Option<Vec<Num>> = args
            .iter()
            .map(|v| {
                let parsed = if boolean_ok {
                    v.to_number(numbers)
                } else {
                    strict_number_for_dialect(v, octal, numbers)
                };
                parsed.and_then(|t| match t {
                    TclValue::Int(i) => Some(Num::Int(i)),
                    TclValue::Float(f) => Some(Num::Float(f)),
                    // A beyond-wide integer argument: the math functions
                    // dispatch over the wide/double pair, so decline rather
                    // than approximate.
                    TclValue::Big(_) => None,
                })
            })
            .collect();
        // The release's own semantics: Jim's `pow` is its `**` operator.
        match dispatch_under(name, &nums.ok_or(())?, self.spelling.numbers()).ok_or(())? {
            Num::Int(i) => Ok(FoldValue::Int(i)),
            Num::Float(f) => Ok(FoldValue::Float(f)),
        }
    }
}

impl tcl_syntax::expr::ExprOps for FoldOps<'_> {
    type Value = FoldValue;
    type Error = ();

    fn literal(&mut self, text: &str) -> Result<FoldValue, ()> {
        Ok(FoldValue::Str(text.to_owned()))
    }
    /// A `"…"` operand is substituted by `expr` — `$var`, `[cmd]` and
    /// backslashes — so its spelling is its value only when it holds none of
    /// them, and a `{…}` operand's backslash-newline is a space in Tcl and
    /// stays as written in Jim. This environment cannot substitute a script,
    /// decode under the document's grammar or tell the two apart, so such an
    /// operand declines: read as its spelling, `if {"$a" eq "x"}` was folded
    /// false where tclsh 8.4 to 9.1 take the branch. The analysis services
    /// substitute a quoted operand ([`ExprServices`]).
    fn string(&mut self, inner: &str, substitutes: bool) -> Result<FoldValue, ()> {
        tcl_syntax::expr::fixed_string_body(inner, substitutes)
            .map(|body| FoldValue::Str(body.to_owned()))
            .ok_or(())
    }
    fn var(&mut self, name: &str) -> Result<FoldValue, ()> {
        match self.env.get(name) {
            Some(EnvValue::Int(i)) => Ok(FoldValue::Int(*i)),
            Some(EnvValue::Float(f)) => Ok(FoldValue::Float(*f)),
            Some(EnvValue::Str(s)) => Ok(FoldValue::Str(s.clone())),
            None => Err(()), // unbound → can't fold
        }
    }
    fn command(&mut self, _script: &str) -> Result<FoldValue, ()> {
        Err(()) // command substitution is opaque at compile time
    }
    fn call(&mut self, function: &str, args: Vec<FoldValue>) -> Result<FoldValue, ()> {
        use tcl_syntax::expr::mathfunc::added_in;
        // A math function's name is case-sensitive: `ABS(-2)` calls
        // `tcl::mathfunc::ABS`, which no release defines (tclsh 8.4 raises
        // `unknown math function "ABS"`, 8.5 to 9.1 `invalid command name`).
        let name = function;
        if reads_the_generator(name) || self.math_requires_tmm_release(name) {
            return Err(());
        }
        // A function newer than the dialect provides has no `::tcl::mathfunc`
        // command to run — folding it would invent a value the real
        // interpreter never yields (it would error), so decline.
        if let (Some(ceiling), Some(since)) = (self.math_since, added_in(name))
            && since > ceiling
        {
            return Err(());
        }
        self.within_tower(&args.iter().collect::<Vec<_>>())?;
        let value = self.math_call(name, &args)?;
        self.within_tower(&[&value])?;
        Ok(value)
    }

    fn arith(&mut self, op: BinOp, left: FoldValue, right: FoldValue) -> Result<FoldValue, ()> {
        // Arithmetic operands are strict numbers: Tcl's `+`/`-`/`*`/… read
        // them with `Tcl_GetNumberFromObj`, which rejects boolean words, so
        // `expr {true + 0}` is an error, not `1`. `strict_number_for_dialect`
        // omits the boolean coercion `to_number`/`parse_literal` add, and
        // additionally honours the dialect's leading-zero rule (see its doc).
        self.within_tower(&[&left, &right])?;
        if self.tower != Tower::Widens
            && (self.is_trapping_wide_remainder(op, &left, &right)
                || self.shifts_past_a_wide(op, &right))
        {
            return Err(());
        }
        let a = strict_number_for_dialect(&left, self.octal, self.numbers).ok_or(())?;
        let b = strict_number_for_dialect(&right, self.octal, self.numbers).ok_or(())?;
        if op == BinOp::Pow && b == TclValue::Int(1) && respells_an_integer(&left, &a) {
            return Err(());
        }
        let value = apply_binary(op, a, b).map(FoldValue::from_tcl).ok_or(())?;
        self.within_tower(&[&value])?;
        Ok(value)
    }
    fn unary(&mut self, op: UnaryOp, value: FoldValue) -> Result<FoldValue, ()> {
        self.within_tower(&[&value])?;
        let result = match op {
            // Logical negation *does* take a boolean (`expr {!true}` → 0), so
            // it keeps the boolean-accepting `to_number` coercion. Truthiness
            // of a bare leading-zero operand is dialect-invariant (a run of
            // zero digits is zero under either reading, and any other
            // leading-zero run is non-zero under both), so no dialect
            // handling is needed here.
            UnaryOp::Not | UnaryOp::WordNot => {
                // `!NaN` is the same boolean-context domain error as `?:` on
                // NaN — decline, never fold a truth value.
                let truthy = match value.to_number(self.numbers).ok_or(())? {
                    TclValue::Float(f) if f.is_nan() => return Err(()),
                    v => v.is_truthy(),
                };
                Ok(FoldValue::Int(i64::from(!truthy)))
            }
            // Arithmetic/bitwise unaries reject boolean words like the binary
            // arithmetic path (`expr {-true}`, `expr {~yes}` are errors), and
            // are dialect-sensitive the same way `arith` is (`expr {-010}`
            // is `-8` in tcl8.x, `-10` in tcl9.0).
            UnaryOp::Pos => {
                match strict_number_for_dialect(&value, self.octal, self.numbers).ok_or(())? {
                    // `+NaN` is "can't use non-numeric floating-point value as
                    // operand" in C — never a foldable value.
                    TclValue::Float(f) if f.is_nan() => Err(()),
                    v => Ok(FoldValue::from_tcl(v)),
                }
            }
            UnaryOp::Neg => match strict_number_for_dialect(&value, self.octal, self.numbers)
                .ok_or(())?
            {
                TclValue::Int(i) => Ok(match i.checked_neg() {
                    Some(n) => FoldValue::Int(n),
                    // −i64::MIN promotes to the bignum tier, exactly as C.
                    None => FoldValue::from_tcl(TclValue::from_big(-num_bigint::BigInt::from(i))),
                }),
                TclValue::Big(b) => Ok(FoldValue::from_tcl(TclValue::from_big(-b))),
                // `-NaN` is the same operand error as `+NaN` — decline.
                TclValue::Float(f) if f.is_nan() => Err(()),
                TclValue::Float(f) => Ok(FoldValue::Float(-f)),
            },
            UnaryOp::BitNot => {
                match strict_number_for_dialect(&value, self.octal, self.numbers).ok_or(())? {
                    TclValue::Int(i) => Ok(FoldValue::Int(!i)),
                    // Two's-complement `~x` is `-x - 1` at any width.
                    TclValue::Big(b) => Ok(FoldValue::from_tcl(TclValue::from_big(-b - 1))),
                    TclValue::Float(_) => Err(()),
                }
            }
        }?;
        self.within_tower(&[&result])?;
        Ok(result)
    }

    fn compare_numeric(
        &mut self,
        left: &FoldValue,
        right: &FoldValue,
    ) -> Option<tcl_syntax::expr::NumericCompare> {
        // `==` / `!=` / `<` / … are polymorphic: Tcl compares numerically only
        // when *both* operands are valid numbers, otherwise as strings. The
        // *strict* number grammar (no boolean words — `parse_literal` would
        // coerce `true`/`yes`/… to `1`/`0`, but Tcl does NOT treat them as
        // numbers for comparison: `expr {"true" == "1"}` → 0 string compare,
        // `expr {"true" + 0}` errors) is applied via `classify_operand`, which
        // also resolves the dialect's leading-zero rule (`08` octal in 8.x,
        // decimal in 9.0). Returning `None` falls the shared evaluator back to
        // `compare_string`, matching Tcl. A leading-zero operand under an
        // unknown dialect is `Ambiguous` → mark the fold unreliable so
        // `eval_tcl_expr` declines entirely rather than pick a dialect.
        if self.beyond_tower(left) || self.beyond_tower(right) {
            self.tower = Tower::Breached;
            return None;
        }
        let (lo, ro) = (
            classify_operand(left, self.octal, self.numbers),
            classify_operand(right, self.octal, self.numbers),
        );
        if matches!(lo, Operand::Ambiguous) || matches!(ro, Operand::Ambiguous) {
            self.decline(DeclineReason::ReleaseAmbiguous(Axis::NumeralGrammar));
            return None;
        }
        match (lo, ro) {
            (Operand::Num(a), Operand::Num(b)) => {
                let outcome = numeric_cmp(a, b);
                if outcome.is_none() {
                    // The comparison itself can't be folded reliably (the 2⁶³
                    // C-UB sliver — see `numeric_cmp`): decline the whole
                    // fold. Returning bare `None` would instead fall back to
                    // a string comparison of two numbers, computing a wrong
                    // value.
                    self.decline(DeclineReason::ReleaseAmbiguous(Axis::Platform));
                }
                outcome
            }
            _ => None,
        }
    }
    fn compare_string(&mut self, left: &FoldValue, right: &FoldValue) -> std::cmp::Ordering {
        let left = self.text_of(left);
        left.cmp(&self.text_of(right))
    }
    fn in_list(&mut self, needle: &FoldValue, list: &FoldValue) -> Result<bool, ()> {
        let n = self.text_of(needle);
        let list = self.text_of(list);
        let elements = self.word_rules.split_list(&list).map_err(|_| ())?;
        Ok(elements.iter().any(|element| *element == n))
    }

    fn to_bool(&mut self, value: &FoldValue) -> Result<bool, ()> {
        // Boolean contexts (`?:`, `&&`, `||`) reject NaN — a domain error in
        // C Tcl ("floating point value is Not a Number"), so the fold
        // declines rather than pick a truth value.
        self.within_tower(&[value])?;
        match value.to_number(self.numbers).ok_or(())? {
            TclValue::Float(f) if f.is_nan() => Err(()),
            v => Ok(v.is_truthy()),
        }
    }
    fn bool_value(&mut self, b: bool) -> FoldValue {
        FoldValue::Int(i64::from(b))
    }
    fn unsupported(&mut self, _what: &str) {}

    /// The iRules dialect string operators (`contains`/`starts_with`/`equals`/
    /// `matches_glob`/`matches_regex`/…) — apply to the operands as strings.
    /// Declines the fold outright unless [`Self::is_irules`] is set: these
    /// operators are only real Tcl outside iRules by way of a lexer bug the
    /// lexer's own `irules_ops()` gate already prevents, but this is the
    /// defence-in-depth check for the call sites that reach this evaluator
    /// with no dialect context to gate on at lex time.
    fn binary_other(
        &mut self,
        op: BinOp,
        left: FoldValue,
        right: FoldValue,
    ) -> Result<FoldValue, ()> {
        if !self.is_irules {
            return Err(());
        }
        let (left, right) = (self.text_of(&left), self.text_of(&right));
        apply_irules_string_op(op, &left, &right)
            .map(FoldValue::from_tcl)
            .ok_or(())
    }
}

/// Render a `TclValue` as a Tcl source literal. Matches Tcl's
/// `Tcl_GetStringFromObj` output for numbers.
#[must_use]
pub fn format_tcl_value(v: &TclValue) -> String {
    match v {
        TclValue::Int(i) => i.to_string(),
        // The shared canonical double formatter (also the runtime's `double`
        // string rep): integer-valued floats get `.0`, plus `Inf`/`NaN`.
        TclValue::Float(f) => tcl_syntax::number::format_double(*f),
        // A bignum's canonical string rep is its decimal spelling.
        TclValue::Big(b) => b.to_string(),
    }
}

// Core dispatch

// Math function calls

// Literals and variables

/// Parse a numeric/boolean literal. Supports `0x`/`0o`/`0b` prefixes,
/// Tcl-style leading-zero decimals (e.g. `0005`), floats, and the
/// Tcl boolean spellings.
#[must_use]
pub fn parse_literal(text: &str) -> Option<TclValue> {
    parse_literal_in(text, NumberSyntax::default())
}

/// [`parse_literal`] under an explicit release grammar — the form the folder
/// uses, so an operand is read for the dialect being compiled for (`0o17` is
/// nothing under 8.4, and `0755` is 493 up to 8.6).
#[must_use]
pub fn parse_literal_in(text: &str, numbers: NumberSyntax) -> Option<TclValue> {
    use tcl_syntax::number::Number;
    // Boolean keywords (`Tcl_GetBoolean`, not part of the number grammar).
    // Accepts unique-prefix spellings (`tr`, `ye`, `of`) like real Tcl.
    if let Some(b) = tcl_syntax::boolean::parse_boolean_word(text) {
        return Some(TclValue::Int(i64::from(b)));
    }
    // The numeric grammar is the shared `tcl_syntax::number` (the same
    // `TclParseNumber` port the runtime const-folds with): `0x`/`0o`/`0b`,
    // leading-zero decimal, `_` separators, `Inf`/`NaN`. A magnitude past a
    // wide builds the exact bignum (`type-tracking.md`), matching C
    // Tcl's seamless promotion.
    match tcl_syntax::number::parse_whole_with(
        text,
        tcl_syntax::number::ParseFlags::for_syntax(numbers),
    )? {
        Number::Int(v) => Some(TclValue::Int(v)),
        Number::Double(d) => Some(TclValue::Float(d)),
        Number::Nan { .. } => Some(TclValue::Float(f64::NAN)),
        Number::Big {
            negative,
            radix,
            digits,
        } => big_from_parts(negative, radix, &digits),
    }
}

/// Build the exact [`TclValue`] of a beyond-wide integer literal from the
/// shared grammar's `Number::Big` parts (mirrors the VM's `value_as_bigint`).
fn big_from_parts(
    negative: bool,
    radix: tcl_syntax::number::Radix,
    digits: &str,
) -> Option<TclValue> {
    let b = num_bigint::BigInt::parse_bytes(digits.as_bytes(), radix as u32)?;
    Some(TclValue::from_big(if negative { -b } else { b }))
}

/// Parse a *strict* Tcl number — the number grammar only, **without** the
/// boolean-word coercion [`parse_literal`] adds. Used for the polymorphic
/// comparison operators, whose numeric-vs-string decision follows Tcl's number
/// rules: `true`/`yes`/`off`/… are strings, not numbers.
///
/// Reads the numeral under `numbers`, so every release-dependent spelling is
/// judged against the fold's own target: `1_0` and `0d1` are numbers only from
/// 9.0, `0o17`/`0b101` only from 8.5. The bare-leading-zero case is decided one
/// level up by [`strict_number_for_dialect`], which can also abstain when the
/// two readings disagree.
fn strict_number(value: &FoldValue, numbers: NumberSyntax) -> Option<TclValue> {
    use tcl_syntax::number::Number;
    match value {
        FoldValue::Int(i) => Some(TclValue::Int(*i)),
        FoldValue::Float(f) => Some(TclValue::Float(*f)),
        FoldValue::Big(b) => Some(TclValue::from_big(b.clone())),
        FoldValue::Str(s) => match tcl_syntax::number::parse_whole_with(
            s,
            tcl_syntax::number::ParseFlags::for_syntax(numbers),
        )? {
            Number::Int(v) => Some(TclValue::Int(v)),
            Number::Double(d) => Some(TclValue::Float(d)),
            Number::Nan { .. } => Some(TclValue::Float(f64::NAN)),
            Number::Big {
                negative,
                radix,
                digits,
            } => big_from_parts(negative, radix, &digits),
        },
    }
}

/// Like [`strict_number`] but for the arithmetic/unary/math-function
/// operand path, which — unlike [`strict_number`]'s comparison callers —
/// must honour the active dialect's leading-zero rule: `Some(true)` = tcl8.x
/// octal (`010` → 8; `08`/`09` are invalid octal, and Tcl raises an error
/// for them in arithmetic context, so this declines rather than guess),
/// `Some(false)` = tcl9.0 decimal (`010` → 10, matching the shared grammar
/// [`strict_number`] already applies).
///
/// `None` (dialect unknown) folds only when the octal and decimal readings
/// *agree* — e.g. `07` is `7` under both (`7` is a valid octal digit), so
/// it isn't actually ambiguous — and declines when they disagree (`010`:
/// octal 8 vs decimal 10) or either reading is invalid (`08`/`09`: invalid
/// octal, valid decimal). This is more precise than blanket-declining every
/// bare leading-zero operand under an unknown dialect while staying sound:
/// the two candidate dialects are the only readings a real Tcl interpreter
/// could apply.
///
/// Unlike [`classify_operand`], a leading-zero operand that fails to parse
/// under the active dialect always declines (`None`) here rather than
/// falling back to a string classification — arithmetic has no string
/// fallback in Tcl (`expr {08 + 1}` is a runtime error under the 8.x octal
/// rule, not a string operation), so "can't fold" is the only sound outcome.
fn strict_number_for_dialect(
    value: &FoldValue,
    octal: Option<bool>,
    numbers: NumberSyntax,
) -> Option<TclValue> {
    let FoldValue::Str(s) = value else {
        return strict_number(value, numbers);
    };
    if is_bare_leading_zero(s) {
        return match octal {
            Some(true) => parse_octal_literal(s),
            Some(false) => strict_number(value, numbers),
            None => match (parse_octal_literal(s), strict_number(value, numbers)) {
                (Some(o), Some(d)) if o == d => Some(o),
                _ => None,
            },
        };
    }
    strict_number(value, numbers)
}

// Binary operators

fn apply_binary(op: BinOp, a: TclValue, b: TclValue) -> Option<TclValue> {
    match op {
        // Arithmetic.
        BinOp::Add => Some(arith(&a, &b, i64::checked_add, |x, y| x + y, |x, y| x + y)?),
        BinOp::Sub => Some(arith(&a, &b, i64::checked_sub, |x, y| x - y, |x, y| x - y)?),
        BinOp::Mul => Some(arith(&a, &b, i64::checked_mul, |x, y| x * y, |x, y| x * y)?),
        BinOp::Div => tcl_div(&a, &b),
        BinOp::Mod => tcl_mod(&a, &b),
        BinOp::Pow => tcl_pow(&a, &b),

        // Shifts and bitwise — integer only (wide or bignum; exact).
        BinOp::LShift => match (&a, &b) {
            (TclValue::Int(0), TclValue::Int(y)) if *y >= 0 => Some(TclValue::Int(0)),
            // The shift count is capped so a folded literal stays small
            // (`1 << 100000` is a real Tcl value but not one worth
            // materialising into source text — decline past the cap).
            (TclValue::Int(_) | TclValue::Big(_), TclValue::Int(y)) if (0..=256).contains(y) => {
                let x = a.to_bigint()?;
                Some(TclValue::from_big(x << u32::try_from(*y).ok()?))
            }
            _ => None,
        },
        BinOp::RShift => match (&a, &b) {
            (TclValue::Int(x), TclValue::Int(y)) if *y >= 0 => {
                // At y == 64 the value has been fully shifted out, so an
                // arithmetic right shift yields the sign bit replicated
                // (0 for non-negative, -1 for negative). Executing `x >> 64`
                // here would panic on shift-overflow in debug builds and mask
                // to `x >> 0` in release. The boundary is therefore `>= 64`,
                // not `> 64` (i64 has 64 bits).
                if *y >= 64 {
                    Some(TclValue::Int(if *x >= 0 { 0 } else { -1 }))
                } else {
                    Some(TclValue::Int(x >> y))
                }
            }
            (TclValue::Big(x), TclValue::Int(y)) if *y >= 0 => {
                use num_traits::Signed;
                // A count past the operand's width collapses to the sign.
                match usize::try_from(*y) {
                    Ok(count) if count <= x.bits() as usize => {
                        Some(TclValue::from_big(x.clone() >> count))
                    }
                    _ => Some(TclValue::Int(if x.is_negative() { -1 } else { 0 })),
                }
            }
            _ => None,
        },
        BinOp::BitAnd => bitwise(&a, &b, |x, y| x & y, |x, y| x & y),
        BinOp::BitOr => bitwise(&a, &b, |x, y| x | y, |x, y| x | y),
        BinOp::BitXor => bitwise(&a, &b, |x, y| x ^ y, |x, y| x ^ y),

        // Numeric comparison — always returns Int(0) or Int(1). A NaN operand
        // is unordered: unequal to everything, ordered against nothing.
        BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
            use std::cmp::Ordering;
            use tcl_syntax::expr::NumericCompare;
            let outcome = numeric_cmp(a, b)?;
            let result = match (op, outcome) {
                (BinOp::Ne, NumericCompare::Unordered) => true,
                (_, NumericCompare::Unordered) => false,
                (BinOp::Eq, NumericCompare::Ordered(o)) => o == Ordering::Equal,
                (BinOp::Ne, NumericCompare::Ordered(o)) => o != Ordering::Equal,
                (BinOp::Lt, NumericCompare::Ordered(o)) => o == Ordering::Less,
                (BinOp::Le, NumericCompare::Ordered(o)) => o != Ordering::Greater,
                (BinOp::Gt, NumericCompare::Ordered(o)) => o == Ordering::Greater,
                (_, NumericCompare::Ordered(o)) => o != Ordering::Less,
            };
            Some(TclValue::Int(i64::from(result)))
        }

        // String-comparison ops (eq/ne/lt/le/gt/ge) are routed through
        // `apply_string_compare` from `eval_binary` before they reach here
        // (they need string, not numeric, operands), as are the
        // short-circuit and iRules string ops.
        BinOp::StrEq
        | BinOp::StrNe
        | BinOp::StrLt
        | BinOp::StrLe
        | BinOp::StrGt
        | BinOp::StrGe
        | BinOp::And
        | BinOp::Or
        | BinOp::WordAnd
        | BinOp::WordOr
        | BinOp::Contains
        | BinOp::StartsWith
        | BinOp::EndsWith
        | BinOp::StrEquals
        | BinOp::Matches
        | BinOp::MatchesGlob
        | BinOp::MatchesRegex
        | BinOp::In
        | BinOp::Ni => None,
    }
}

/// Integer-only bitwise operator over the wide/bignum tiers (`num-bigint`'s
/// negative-operand semantics are two's-complement, matching Tcl).
fn bitwise<F, B>(a: &TclValue, b: &TclValue, int_op: F, big_op: B) -> Option<TclValue>
where
    F: FnOnce(i64, i64) -> i64,
    B: FnOnce(&num_bigint::BigInt, &num_bigint::BigInt) -> num_bigint::BigInt,
{
    match (a, b) {
        (TclValue::Int(x), TclValue::Int(y)) => Some(TclValue::Int(int_op(*x, *y))),
        (TclValue::Big(_) | TclValue::Int(_), TclValue::Big(_) | TclValue::Int(_)) => {
            Some(TclValue::from_big(big_op(&a.to_bigint()?, &b.to_bigint()?)))
        }
        _ => None,
    }
}

/// Whether a value's `f64` view is exact — always true for wides and floats
/// (the wide→double rounding is C's own conversion), and true for a bignum
/// only when the conversion round-trips. An inexact bignum→double declines
/// the fold rather than depend on rounding-parity with `TclBignumToDouble`.
fn big_to_f64_exact(v: &TclValue) -> bool {
    match v {
        TclValue::Big(b) => num_traits::FromPrimitive::from_f64(v.as_f64())
            .is_some_and(|back: num_bigint::BigInt| back == *b),
        TclValue::Int(_) | TclValue::Float(_) => true,
    }
}

fn arith<F, B, G>(a: &TclValue, b: &TclValue, int_op: F, big_op: B, float_op: G) -> Option<TclValue>
where
    F: FnOnce(i64, i64) -> Option<i64>,
    B: FnOnce(&num_bigint::BigInt, &num_bigint::BigInt) -> num_bigint::BigInt,
    G: FnOnce(f64, f64) -> f64,
{
    match (a, b) {
        // Wide fast path; overflow promotes to the exact bignum tier
        // (never wraps, never declines — C Tcl's seamless promotion).
        (TclValue::Int(x), TclValue::Int(y)) => Some(match int_op(*x, *y) {
            Some(r) => TclValue::Int(r),
            None => TclValue::from_big(big_op(
                &num_bigint::BigInt::from(*x),
                &num_bigint::BigInt::from(*y),
            )),
        }),
        // Any float operand contaminates to double arithmetic — including a
        // bignum operand, with C's same double-conversion rounding. Two
        // divergence guards, pinned against tclsh:
        // - a NaN *result* is C's "domain error" (`Inf - Inf`, `Inf * 0`),
        //   and a NaN *operand* is "can't use non-numeric floating-point
        //   value" — both decline (the NaN result covers both);
        // - a bignum whose double conversion is inexact declines rather
        //   than bet on rounding parity with C's `TclBignumToDouble`.
        (TclValue::Float(_), _) | (_, TclValue::Float(_)) => {
            if !big_to_f64_exact(a) || !big_to_f64_exact(b) {
                return None;
            }
            let r = float_op(a.as_f64(), b.as_f64());
            if r.is_nan() {
                return None;
            }
            Some(TclValue::Float(r))
        }
        // At least one bignum, no float: exact arbitrary precision.
        _ => Some(TclValue::from_big(big_op(&a.to_bigint()?, &b.to_bigint()?))),
    }
}

/// Numeric comparison outcome for two folded numbers, exact across the whole
/// wide range (C Tcl's `TclCompareTwoNumbers` — a both-as-`f64` comparison
/// merges distinct wides above 2⁵³), with NaN as `Unordered` (Tcl's "`!=` is
/// true, every other comparison false" rule).
///
/// `None` declines the fold: a double equal to exactly 2⁶³ compared against a
/// wide that rounds onto it hits undefined behaviour in C Tcl's double→wide
/// cast, and real interpreters answer platform-dependently (x86-64 tclsh 8.6
/// says the wide is *greater*; the saturating ARM64 conversion says *equal*;
/// the exact answer is *less*). No fold can match every runtime, so none is
/// made.
fn numeric_cmp(a: TclValue, b: TclValue) -> Option<tcl_syntax::expr::NumericCompare> {
    use tcl_syntax::expr::NumericCompare;
    Some(match (a, b) {
        (TclValue::Int(x), TclValue::Int(y)) => NumericCompare::Ordered(x.cmp(&y)),
        (TclValue::Float(x), TclValue::Float(y)) => NumericCompare::from_partial(x.partial_cmp(&y)),
        (TclValue::Int(x), TclValue::Float(y)) => int_vs_double(x, y)?,
        (TclValue::Float(x), TclValue::Int(y)) => match int_vs_double(y, x)? {
            NumericCompare::Ordered(ord) => NumericCompare::Ordered(ord.reverse()),
            NumericCompare::Unordered => NumericCompare::Unordered,
        },
        // Integer-vs-integer with a bignum side is exact at any width; a
        // bignum is canonical (beyond i64), so against a wide only the sign
        // matters and against a double the bignum's double view is what C
        // compares (`mp_int` → double, same rounding).
        (TclValue::Big(x), TclValue::Big(y)) => NumericCompare::Ordered(x.cmp(&y)),
        (TclValue::Big(x), TclValue::Int(y)) => {
            NumericCompare::Ordered(x.cmp(&num_bigint::BigInt::from(y)))
        }
        (TclValue::Int(x), TclValue::Big(y)) => {
            NumericCompare::Ordered(num_bigint::BigInt::from(x).cmp(&y))
        }
        (TclValue::Big(x), TclValue::Float(y)) => big_vs_double(&x, y),
        (TclValue::Float(x), TclValue::Big(y)) => match big_vs_double(&y, x) {
            NumericCompare::Ordered(o) => NumericCompare::Ordered(o.reverse()),
            NumericCompare::Unordered => NumericCompare::Unordered,
        },
    })
}

/// Exact bignum-vs-double comparison — C converts the double to a bignum
/// (`Tcl_InitBignumFromDouble`) and compares exactly, so
/// `18446744073709551617 == 1.8446744073709552e19` is FALSE even though the
/// bignum's rounded double view equals the float. NaN is unordered; ±Inf
/// orders past every integer; a finite double compares by exact integer
/// part with the fraction as tiebreak.
fn big_vs_double(x: &num_bigint::BigInt, d: f64) -> tcl_syntax::expr::NumericCompare {
    use std::cmp::Ordering;
    use tcl_syntax::expr::NumericCompare;
    if d.is_nan() {
        return NumericCompare::Unordered;
    }
    if d.is_infinite() {
        return NumericCompare::Ordered(if d > 0.0 {
            Ordering::Less
        } else {
            Ordering::Greater
        });
    }
    let trunc = <num_bigint::BigInt as num_traits::FromPrimitive>::from_f64(d.trunc())
        .expect("finite double truncation is an exact integer");
    match x.cmp(&trunc) {
        Ordering::Equal => {
            let frac = d.fract();
            NumericCompare::Ordered(if frac > 0.0 {
                Ordering::Less
            } else if frac < 0.0 {
                Ordering::Greater
            } else {
                Ordering::Equal
            })
        }
        other => NumericCompare::Ordered(other),
    }
}

/// Exact wide-vs-double comparison, declining (`None`) in the C-UB sliver
/// documented on [`numeric_cmp`].
fn int_vs_double(w: i64, d: f64) -> Option<tcl_syntax::expr::NumericCompare> {
    use tcl_syntax::expr::NumericCompare;
    // 2⁶³ as a double. A wide in (2⁶³−1024, 2⁶³) rounds onto it, which is the
    // window where C Tcl's `(Tcl_WideInt) d2` conversion is undefined.
    const TWO_POW_63: f64 = 9_223_372_036_854_775_808.0;
    if d == TWO_POW_63 && w as f64 == TWO_POW_63 {
        return None;
    }
    Some(
        tcl_syntax::number::compare_int_double(i128::from(w), d)
            .map_or(NumericCompare::Unordered, NumericCompare::Ordered),
    )
}

fn tcl_div(a: &TclValue, b: &TclValue) -> Option<TclValue> {
    use num_integer::Integer;
    match (a, b) {
        (TclValue::Int(_), TclValue::Int(0)) => None,
        (TclValue::Int(x), TclValue::Int(y)) => {
            // Floor division: r and y must have the same sign,
            // otherwise subtract 1 from the truncated quotient.
            // `i64::MIN / -1` overflows a wide — promote to the bignum tier
            // like every other integer overflow.
            match x.checked_div(*y) {
                Some(q) => {
                    let r = x.checked_rem(*y)?;
                    if r != 0 && (r.signum() != y.signum()) {
                        Some(TclValue::Int(q.checked_sub(1)?))
                    } else {
                        Some(TclValue::Int(q))
                    }
                }
                None => Some(TclValue::from_big(
                    num_bigint::BigInt::from(*x).div_floor(&num_bigint::BigInt::from(*y)),
                )),
            }
        }
        // Exact floor division on the bignum tier — the shared tower
        // semantics (`tcl_syntax::number_tower`).
        (TclValue::Big(_) | TclValue::Int(_), TclValue::Big(_) | TclValue::Int(_)) => {
            let (x, y) = (a.to_bigint()?, b.to_bigint()?);
            tcl_syntax::number_tower::int_div(&x, &y).map(TclValue::from_big)
        }
        _ => {
            // A non-zero numerator over a zero divisor is Inf/-Inf, a real
            // (foldable) Tcl value — only 0.0/0.0 is a domain error
            // (tclsh: `expr {5.0/0.0}` -> Inf, `expr {0.0/0.0}` errors).
            // IEEE-754 division naturally produces NaN for exactly that
            // case, so decline on NaN rather than blanket-declining
            // whenever the divisor is zero — the same pattern `tcl_pow`'s
            // float path already uses below.
            let r = a.as_f64() / b.as_f64();
            if r.is_nan() {
                return None;
            }
            Some(TclValue::Float(r))
        }
    }
}

fn tcl_mod(a: &TclValue, b: &TclValue) -> Option<TclValue> {
    match (a, b) {
        (TclValue::Int(_), TclValue::Int(0)) => None,
        (TclValue::Int(x), TclValue::Int(y)) => {
            // Sign follows divisor. `i64::MIN % -1` overflows the checked
            // rem — the true result is 0.
            // `i64::MIN % -1` overflows the checked rem — the true result is 0.
            let r = x.checked_rem(*y).unwrap_or_default();
            if r != 0 && (r.signum() != y.signum()) {
                Some(TclValue::Int(r.checked_add(*y)?))
            } else {
                Some(TclValue::Int(r))
            }
        }
        // Floor modulus on the bignum tier — the shared tower semantics.
        (TclValue::Big(_) | TclValue::Int(_), TclValue::Big(_) | TclValue::Int(_)) => {
            let (x, y) = (a.to_bigint()?, b.to_bigint()?);
            tcl_syntax::number_tower::int_mod(&x, &y).map(TclValue::from_big)
        }
        _ => None, // Tcl 9.0 rejects floats for `%`.
    }
}

/// Whether `value`, read from `operand`, would print another spelling. C Tcl
/// returns the base of `** 1` itself (`expr {0x10 ** 1}` is `0x10` under
/// tclsh 8.5 to 9.1) where Jim computes `16`.
fn respells_an_integer(operand: &FoldValue, value: &TclValue) -> bool {
    match (operand, value) {
        (FoldValue::Str(text), TclValue::Int(value)) => value.to_string() != *text,
        (FoldValue::Str(text), TclValue::Big(value)) => value.to_string() != *text,
        _ => false,
    }
}

fn tcl_pow(a: &TclValue, b: &TclValue) -> Option<TclValue> {
    if matches!(a, TclValue::Float(_)) || matches!(b, TclValue::Float(_)) {
        let fa = a.as_f64();
        let fb = b.as_f64();
        if fa == 0.0 && fb < 0.0 {
            return None;
        }
        if fa < 0.0 && (!fb.is_finite() || fb.fract() != 0.0) {
            return None;
        }
        let r = fa.powf(fb);
        if r.is_nan() {
            return None;
        }
        return Some(TclValue::Float(r));
    }
    // Integer path — the shared tower semantics (`INST_EXPON`'s collapses,
    // the 2^28 exponent ceiling, exact bignum powers). The exponent must be
    // a wide: a beyond-wide exponent with |base| > 1 is C's "exponent too
    // large" runtime error, and with a negative bignum exponent the result
    // collapses to 0 (base magnitude ≥ 2 by bignum canonicality).
    let y = match b {
        TclValue::Int(y) => *y,
        TclValue::Big(yy) => {
            use num_traits::{One, Signed, Zero};
            // The 0 / ±1 base collapses hold for ANY exponent magnitude and
            // precede the negative-exponent rule: `0 ** -big` is C's
            // domain error (decline the fold so it surfaces), `1 ** ±big`
            // is 1, `(-1) ** ±big` is ±1 by exponent parity. Only then
            // does |base| ≥ 2 collapse a negative exponent to 0.
            let xb = a.to_bigint()?;
            if xb.is_zero() {
                return None;
            }
            if xb.is_one() {
                return Some(TclValue::Int(1));
            }
            if (-&xb).is_one() {
                let even = (yy % 2u8).is_zero();
                return Some(TclValue::Int(if even { 1 } else { -1 }));
            }
            return if yy.is_negative() {
                Some(TclValue::Int(0))
            } else {
                None
            };
        }
        TclValue::Float(_) => return None,
    };
    let x = a.to_bigint()?;
    tcl_syntax::number_tower::int_pow(&x, y).map(TclValue::from_big)
}

// Unary operators

// iRules string ops

/// Split a Tcl list string into its decoded element values.
///
/// A thin wrapper over the word-value owner's tolerant split
/// ([`tcl_syntax::word_rules::WordValueRules::split_list_tolerant`]):
/// membership (`in` / `ni`) compares against decoded element values, and
/// element *counts* (`llength` folds) need the full grammar so an escaped
/// separator like `a\ b` counts as one element.  Tolerant of a malformed tail
/// so folding a partial list still yields a best-effort element list rather
/// than nothing.
///
/// `rules` are the document dialect's word-value rules, so a `JimTcl`
/// document's list divides the way its own runtime divides it.
pub(crate) fn split_tcl_list(
    text: &str,
    rules: tcl_syntax::word_rules::WordValueRules,
) -> Vec<String> {
    rules
        .split_list_tolerant(text)
        .into_iter()
        .map(std::borrow::Cow::into_owned)
        .collect()
}

/// Apply an iRules string operator to two rendered string operands.
///
/// Reached only through [`FoldOps::binary_other`], which the shared
/// [`tcl_syntax::expr::eval`] tree-walk calls for the operators its own
/// `match` does not handle.  That match already covers `equals`
/// ([`BinOp::StrEquals`], via `compare_string` alongside `eq`) and `in` /
/// `ni` (via `in_list`), so those three never arrive here — the arms that
/// re-implemented them were unreachable, and re-implementing `in`/`ni` with
/// a private list split risked disagreeing with the shared `in_list`
/// semantics if either drifted.
fn apply_irules_string_op(op: BinOp, left: &str, right: &str) -> Option<TclValue> {
    let res = match op {
        BinOp::Contains => left.contains(right),
        BinOp::StartsWith => left.starts_with(right),
        BinOp::EndsWith => left.ends_with(right),
        BinOp::Matches | BinOp::MatchesGlob => tcl_syntax::glob::string_match(right, left),
        // `matches_regex` is deliberately *not* constant-folded (along
        // with any other / unsupported operator): the Rust `regex` crate
        // is not Tcl's ARE engine — classes, anchors, word boundaries,
        // embedded options and greediness all differ — so folding here
        // could disagree with runtime.  Decline to evaluate and defer to
        // the runtime regex engine.
        _ => return None,
    };
    Some(TclValue::Int(i64::from(res)))
}

// The engine adapter: the shared walk over the analysis services

/// Whether the math function `name` reads or seeds the interpreter's random
/// generator, whose state no evaluation can know.
fn reads_the_generator(name: &str) -> bool {
    // value-transfer-ok: irreducible — `rand` and `srand` read and seed the
    // interpreter's generator, which no evaluation can know.
    matches!(name, "rand" | "srand")
}

/// Why an evaluation under the analysis services stopped short of a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExprStop {
    /// An input the solver has not reached yet.
    Pending,
    /// No value, for the recorded reason.
    Declined(DeclineReason),
    /// A nested invocation did not complete normally: the evaluation ends
    /// with that completion and the writes made so far.
    Ended,
}

impl ExprStop {
    /// The stop an input service's answer stands for.
    fn of_answer(answer: &EvalAnswer) -> Self {
        match answer {
            EvalAnswer::Pending => Self::Pending,
            EvalAnswer::Declined(reason) => Self::Declined(*reason),
            // A service that answers an outcome where a value was asked for
            // is malformed.
            EvalAnswer::Evaluated(_) => Self::Declined(DeclineReason::Unsupported),
        }
    }
}

/// The shared engine's answer for one expression under the analysis
/// services.
#[derive(Debug, Clone, PartialEq)]
pub enum ExprAnswer {
    /// The expression's full value: the number Tcl normalises a numeric
    /// result to, or the string result itself.
    Value(ExactValue),
    /// An input has not reached a usable fact.
    Pending,
    /// No value, for the recorded reason.
    Declined(DeclineReason),
    /// The evaluation ended on a nested invocation that did not complete
    /// normally, with that completion: no value, and the writes the state
    /// holds are the ones that ran before it.
    Ended(Box<CompletionOutcome>),
}

/// The environment the services' value model never reads: every `$name`
/// goes through [`AnalysisInputs::variable`].
static NO_ENV: std::sync::LazyLock<Env> = std::sync::LazyLock::new(Env::new);

/// The engine's `ExprOps` over the analysis inputs: `var` reads through
/// `variable`, `command` through `nested`, `call` through `math_function`
/// and the shared dispatcher, and a quoted operand is substituted as
/// `expr` substitutes it. The value semantics — the numeral grammar, the
/// comparisons, the arithmetic — are the const-folder's ([`FoldOps`]), so
/// an expression answers here what it answers there; what differs is where
/// an operand's value comes from, and that a stop says why.
pub(crate) struct ExprServices<'a> {
    inputs: &'a dyn AnalysisInputs,
    state: &'a mut EvaluationState,
    budget: &'a mut Budget,
    fold: FoldOps<'static>,
    /// Whether the target widens an integer past a wide and reads `Inf`:
    /// `Some(true)` from 8.5 (and for a caller that names no dialect, which
    /// reads as 9.0), `Some(false)` for a 8.4 runtime, `None` for a profile
    /// whose runtime names no release.
    widens: Option<bool>,
    /// The first stop an infallible hook raised (a comparison over an
    /// operand the target's integer tower cannot read).
    stopped: Option<DeclineReason>,
    /// The completion a nested invocation ended the evaluation with.
    ended: Option<CompletionOutcome>,
    /// The document's lexer configuration, for a quoted operand's
    /// substitution.
    lexer: tcl_lexer::LexerConfig,
    /// The nested scripts a release-less walk has run, replayed for each
    /// later release ([`unanimous_answer`]); `None` outside that walk.
    nested_runs: Option<Vec<NestedRun>>,
}

/// One nested script a release-less walk ran: the state it ran from, the
/// state it left and its answer.
struct NestedRun {
    script: String,
    before: EvaluationState,
    after: EvaluationState,
    answer: EvalAnswer,
}

impl<'a> ExprServices<'a> {
    /// Services over `inputs`, recording nested evidence in `state` and
    /// charging `budget`.
    pub(crate) fn new(
        inputs: &'a dyn AnalysisInputs,
        state: &'a mut EvaluationState,
        budget: &'a mut Budget,
    ) -> Self {
        let profile = inputs.context().profile;
        Self {
            inputs,
            state,
            budget,
            fold: FoldOps::for_services(FoldPolicy::default()),
            widens: Some(true),
            stopped: None,
            ended: None,
            lexer: tcl_lexer::LexerConfig::for_profile(profile),
            nested_runs: None,
        }
    }

    /// The answer of a nested script. The inputs answer it under the
    /// document's own profile, whichever release's policy reads it, so a
    /// release-less walk asks them once and replays the run, its writes
    /// included, for each later release from the same state.
    fn nested_answer(&mut self, script: &str) -> EvalAnswer {
        let Some(runs) = self.nested_runs.as_mut() else {
            return self.inputs.nested(script, self.state);
        };
        if let Some(run) = runs
            .iter()
            .find(|run| run.script == script && run.before == *self.state)
        {
            self.state.clone_from(&run.after);
            return run.answer.clone();
        }
        let before = self.state.clone();
        let answer = self.inputs.nested(script, self.state);
        runs.push(NestedRun {
            script: script.to_owned(),
            before,
            after: self.state.clone(),
            answer: answer.clone(),
        });
        answer
    }

    /// Take the value semantics `policy` states.
    fn configure(&mut self, policy: FoldPolicy) {
        self.fold = FoldOps::for_services(policy);
        self.fold.spelling = self
            .fold
            .spelling
            .with_precision_written(self.inputs.context().precision_written);
        self.widens = policy.dialect.map_or(Some(true), |profile| {
            profile
                .runtime_base
                .map(|release| release >= tcl_dialect::TclVersion::V8_5)
        });
        self.stopped = None;
    }

    /// A cancellation point: every service call is one.
    fn checkpoint(&self) -> Result<(), ExprStop> {
        if self.budget.is_cancelled() {
            return Err(ExprStop::Declined(DeclineReason::Budget(
                BudgetLimit::Cancelled,
            )));
        }
        Ok(())
    }

    /// Why a beyond-wide integer or an infinity has no value here: 8.4
    /// computes something else (it wraps, or raises on `Inf`), and a
    /// profile that names no release cannot say which.
    fn tower_reason(&self) -> DeclineReason {
        match self.widens {
            Some(_) => DeclineReason::WrongRepresentation,
            None => DeclineReason::ReleaseAmbiguous(Axis::IntTower),
        }
    }

    /// `Err` when an operand or result is a beyond-wide integer or an
    /// infinity the target does not widen to — an intermediate one too:
    /// `expr {(1e308 * 10) > 0}` is 1 from 8.5, and tclsh 8.4 raises
    /// `floating-point value too large to represent` at the product.
    fn tower(&self, values: &[&FoldValue]) -> Result<(), ExprStop> {
        if self.widens != Some(true)
            && values
                .iter()
                .any(|value| past_the_wide_tower(value, self.fold.octal, self.fold.numbers))
        {
            return Err(ExprStop::Declined(self.tower_reason()));
        }
        Ok(())
    }

    /// An exact input as an engine operand: its numeric classification when
    /// it has one, else its text.
    fn operand_of(value: &ExactValue) -> Result<FoldValue, ExprStop> {
        match value.numeric {
            Some(NumericValue::Int(i)) => Ok(FoldValue::Int(i)),
            Some(NumericValue::Float(f)) => Ok(FoldValue::Float(f)),
            Some(NumericValue::Bool(b)) => Ok(FoldValue::Int(i64::from(b))),
            None => value
                .as_str()
                .map(|text| FoldValue::Str(text.to_owned()))
                .map_err(ExprStop::Declined),
        }
    }

    /// Whether `left / right` and `left % right` are integer operations
    /// over a zero divisor: the one arithmetic failure whose completion every
    /// release words alike. A float operand makes the operation floating
    /// point (`1 / 0.0` is `Inf`), and an operand that reads as no integer
    /// raises another error the engine does not word.
    fn divides_integers_by_zero(&self, left: &FoldValue, right: &FoldValue) -> bool {
        let integer = |value: &FoldValue| {
            strict_number_for_dialect(value, self.fold.octal, self.fold.numbers)
        };
        matches!(
            (integer(left), integer(right)),
            (
                Some(TclValue::Int(_) | TclValue::Big(_)),
                Some(TclValue::Int(0))
            )
        )
    }

    /// The error a division by an integer zero raises: `divide by zero`,
    /// `-errorcode` `ARITH DIVZERO {divide by zero}`, in every release
    /// (tclsh 8.4 to 9.1), raised before any write the expression's own
    /// commands have not already made.
    fn divide_by_zero(&mut self) -> ExprStop {
        self.ended = Some(CompletionOutcome::Error {
            written: self.state.writes.len(),
            message: ExactValueOrUnavailable::exact_text("divide by zero"),
            error_code: ExactValueOrUnavailable::exact_text("ARITH DIVZERO {divide by zero}"),
        });
        ExprStop::Ended
    }

    /// The expression's full value, as `expr` returns it: a string result
    /// that reads as a number under the target's grammar is that number's
    /// canonical form (`expr {"0x10"}` is 16, `expr {" 5 "}` is 5), and any
    /// other string is the result (`expr {"x"}` is `x`, `expr {"true"}` is
    /// `true`).
    fn full_value(&self, value: &FoldValue) -> Result<ExactValue, DeclineReason> {
        if self.widens != Some(true)
            && matches!(value, FoldValue::Str(text)
                if tcl_syntax::number::is_out_of_range_double(text, self.fold.numbers))
        {
            return Err(self.tower_reason());
        }
        let number = match value {
            FoldValue::Str(text) => {
                match classify_operand(value, self.fold.octal, self.fold.numbers) {
                    Operand::Num(number) => number,
                    Operand::Str => return Ok(ExactValue::text(text.clone())),
                    Operand::Ambiguous => {
                        return Err(DeclineReason::ReleaseAmbiguous(Axis::NumeralGrammar));
                    }
                }
            }
            FoldValue::Int(i) => TclValue::Int(*i),
            FoldValue::Big(b) => TclValue::from_big(b.clone()),
            FoldValue::Float(f) => TclValue::Float(*f),
        };
        match number {
            // The release's own string rep, or none where it would not be
            // the value's: a computed `INT64_MIN` is `-8` on 8.4 and 8.5.
            TclValue::Int(i) => tcl_syntax::number::spell_wide(i, self.fold.spelling)
                .map(|_| ExactValue::int(i))
                .ok_or(DeclineReason::Unspellable),
            TclValue::Big(_) if self.widens != Some(true) => Err(self.tower_reason()),
            // A beyond-wide integer is its canonical decimal spelling, which
            // a later fold re-reads exactly.
            TclValue::Big(b) => Ok(ExactValue::text(b.to_string())),
            // `expr` raises on a NaN result: a domain error, never a value.
            TclValue::Float(f) if f.is_nan() => Err(DeclineReason::WrongRepresentation),
            TclValue::Float(f) if f.is_infinite() && self.widens != Some(true) => {
                Err(self.tower_reason())
            }
            // The release's spelling, when it reads back as the value: 2^64
            // is `1.844674407370955e+19` from 8.5, which reads back as
            // 2^64 - 2048, and `1.0/3` is `0.333333333333` under 8.4 and Jim.
            TclValue::Float(f) => tcl_syntax::number::spell_double(f, self.fold.spelling)
                .map(|text| ExactValue {
                    bytes: text.into_bytes(),
                    numeric: Some(NumericValue::Float(f)),
                    representation: RepresentationEvidence::Unknown,
                })
                .ok_or(DeclineReason::Unspellable),
        }
    }
}

impl FoldOps<'static> {
    /// The value semantics the analysis services evaluate under: `policy`'s
    /// numeral grammar and operator set, reading no environment. The math
    /// functions' availability is the `math_function` service's.
    fn for_services(policy: FoldPolicy) -> Self {
        Self {
            env: &NO_ENV,
            declined: None,
            tower: Tower::Widens,
            octal: policy.octal,
            numbers: policy.numbers_or_inferred(),
            spelling: policy.spelling(),
            math_since: None,
            is_irules: policy.is_irules,
            word_rules: policy.word_rules,
        }
    }
}

/// A fold operation's refusal: the program raises (a non-numeric operand,
/// division by zero, a domain error) or the model does not compute it, and
/// either way an error is never a value.
const fn refused(_: ()) -> ExprStop {
    ExprStop::Declined(DeclineReason::WrongRepresentation)
}

impl tcl_syntax::expr::ExprOps for ExprServices<'_> {
    type Value = FoldValue;
    type Error = ExprStop;

    fn literal(&mut self, text: &str) -> Result<FoldValue, ExprStop> {
        Ok(FoldValue::Str(text.to_owned()))
    }

    /// A `"…"` operand is substituted as a quoted word is: its variables
    /// read through `variable`, its scripts through `nested`, its escapes
    /// decoded under the document's grammar. A `{…}` operand is its body,
    /// unless a backslash-newline in it leaves the value to the dialect.
    fn string(&mut self, inner: &str, substitutes: bool) -> Result<FoldValue, ExprStop> {
        use tcl_lexer::word_parts::{SubstFlags, WordBody, WordPart as Part, decompose};
        if !substitutes {
            return tcl_syntax::expr::fixed_string_body(inner, false)
                .map(|body| FoldValue::Str(body.to_owned()))
                .ok_or(ExprStop::Declined(DeclineReason::NotExact));
        }
        let parts = match decompose(inner.as_bytes(), SubstFlags::default(), self.lexer) {
            WordBody::Literal(_) => return Ok(FoldValue::Str(inner.to_owned())),
            WordBody::Parts(parts) => parts,
        };
        let mut bytes = Vec::with_capacity(inner.len());
        for part in parts {
            match part {
                Part::Text(text) => bytes.extend_from_slice(&text),
                Part::Variable(reference) => {
                    let name = crate::value_transfer::variable_name(&reference)
                        .map_err(ExprStop::Declined)?;
                    let value = tcl_syntax::expr::ExprOps::var(self, &name)?;
                    bytes.extend_from_slice(self.fold.text_of(&value).as_bytes());
                }
                Part::Command(script) => {
                    let script = std::str::from_utf8(script)
                        .map_err(|_| ExprStop::Declined(DeclineReason::NotText))?;
                    let value = tcl_syntax::expr::ExprOps::command(self, script)?;
                    bytes.extend_from_slice(self.fold.text_of(&value).as_bytes());
                }
                Part::ParseError(_) => {
                    return Err(ExprStop::Declined(DeclineReason::WrongRepresentation));
                }
            }
        }
        String::from_utf8(bytes)
            .map(FoldValue::Str)
            .map_err(|_| ExprStop::Declined(DeclineReason::NotText))
    }

    /// A read consults the state's own writes before the inputs at the
    /// program point: after `[incr x]` the next `$x` is the incremented
    /// value.
    fn var(&mut self, name: &str) -> Result<FoldValue, ExprStop> {
        self.checkpoint()?;
        let value = match self.state.written(name) {
            WrittenPlace::Exact(value) => value,
            WrittenPlace::Unknown => return Err(ExprStop::Declined(DeclineReason::NotExact)),
            WrittenPlace::Untouched => self
                .inputs
                .variable(name, FactDomain::ExactValue)
                .exact()
                .map_err(|answer| ExprStop::of_answer(&answer))?,
        };
        Self::operand_of(&value)
    }

    fn command(&mut self, script: &str) -> Result<FoldValue, ExprStop> {
        self.checkpoint()?;
        let outcome = match self.nested_answer(script) {
            EvalAnswer::Evaluated(outcome) => outcome,
            answer => return Err(ExprStop::of_answer(&answer)),
        };
        if outcome.completion != CompletionOutcome::Normal {
            self.ended = Some(outcome.completion);
            return Err(ExprStop::Ended);
        }
        match &outcome.result {
            ExactValueOrUnavailable::Exact(value) => Self::operand_of(value),
            ExactValueOrUnavailable::Unavailable(_) => {
                Err(ExprStop::Declined(DeclineReason::NotExact))
            }
        }
    }

    fn call(&mut self, function: &str, args: Vec<FoldValue>) -> Result<FoldValue, ExprStop> {
        self.checkpoint()?;
        if reads_the_generator(function) || self.fold.math_requires_tmm_release(function) {
            return Err(ExprStop::Declined(DeclineReason::Unsupported));
        }
        let binding = self
            .inputs
            .math_function(function)
            .map_err(ExprStop::Declined)?;
        if !self.state.evidence.bindings.contains(&binding) {
            self.state.evidence.bindings.push(binding);
        }
        let operands: Vec<&FoldValue> = args.iter().collect();
        self.tower(&operands)?;
        let value = self.fold.math_call(function, &args).map_err(refused)?;
        self.tower(&[&value])?;
        Ok(value)
    }

    fn arith(
        &mut self,
        op: BinOp,
        left: FoldValue,
        right: FoldValue,
    ) -> Result<FoldValue, ExprStop> {
        self.tower(&[&left, &right])?;
        if self.widens != Some(true)
            && (self.fold.is_trapping_wide_remainder(op, &left, &right)
                || self.fold.shifts_past_a_wide(op, &right))
        {
            return Err(ExprStop::Declined(self.tower_reason()));
        }
        if matches!(op, BinOp::Div | BinOp::Mod) && self.divides_integers_by_zero(&left, &right) {
            return Err(self.divide_by_zero());
        }
        let value = self.fold.arith(op, left, right).map_err(refused)?;
        self.tower(&[&value])?;
        Ok(value)
    }

    fn unary(&mut self, op: UnaryOp, value: FoldValue) -> Result<FoldValue, ExprStop> {
        self.tower(&[&value])?;
        let value = self.fold.unary(op, value).map_err(refused)?;
        self.tower(&[&value])?;
        Ok(value)
    }

    fn binary_other(
        &mut self,
        op: BinOp,
        left: FoldValue,
        right: FoldValue,
    ) -> Result<FoldValue, ExprStop> {
        self.fold
            .binary_other(op, left, right)
            .map_err(|()| ExprStop::Declined(DeclineReason::Unsupported))
    }

    fn compare_numeric(
        &mut self,
        left: &FoldValue,
        right: &FoldValue,
    ) -> Option<tcl_syntax::expr::NumericCompare> {
        if self.stopped.is_none()
            && let Err(ExprStop::Declined(reason)) = self.tower(&[left, right])
        {
            self.stopped = Some(reason);
        }
        self.fold.compare_numeric(left, right)
    }

    fn compare_string(&mut self, left: &FoldValue, right: &FoldValue) -> std::cmp::Ordering {
        self.fold.compare_string(left, right)
    }

    fn in_list(&mut self, needle: &FoldValue, list: &FoldValue) -> Result<bool, ExprStop> {
        self.fold.in_list(needle, list).map_err(refused)
    }

    fn to_bool(&mut self, value: &FoldValue) -> Result<bool, ExprStop> {
        self.tower(&[value])?;
        self.fold.to_bool(value).map_err(refused)
    }

    fn bool_value(&mut self, b: bool) -> FoldValue {
        FoldValue::Int(i64::from(b))
    }

    fn unsupported(&mut self, what: &str) -> ExprStop {
        // An unparsed expression is the program's syntax error; any other
        // unsupported construct is one this model does not evaluate.
        ExprStop::Declined(if what == "syntax error in expression" {
            DeclineReason::WrongRepresentation
        } else {
            DeclineReason::Unsupported
        })
    }
}

/// The nodes of `node`, the work its evaluation is charged before it runs.
fn node_count(node: &ExprNode) -> u64 {
    1 + match node {
        ExprNode::Unary { operand, .. } => node_count(operand),
        ExprNode::Binary { left, right, .. } => node_count(left) + node_count(right),
        ExprNode::Ternary {
            condition,
            true_branch,
            false_branch,
        } => node_count(condition) + node_count(true_branch) + node_count(false_branch),
        ExprNode::Call { args, .. } => args.iter().map(node_count).sum(),
        ExprNode::Literal { .. }
        | ExprNode::String { .. }
        | ExprNode::CompiledWord { .. }
        | ExprNode::Var { .. }
        | ExprNode::Command { .. }
        | ExprNode::Raw { .. } => 0,
    }
}

/// Evaluate `node` under the analysis services and `policy`'s value
/// semantics: the engine's full value, or why there is none. One work unit
/// per node is charged before the walk; each service call is a
/// cancellation point.
///
/// Under a profile that names no release, the answer is the one every
/// release's own policy gives, quoted operands read under each release's
/// escapes; a release with no answer, or two that disagree, declines
/// (#2431).
pub(crate) fn evaluate_expression(
    node: &ExprNode,
    services: &mut ExprServices<'_>,
    policy: FoldPolicy,
) -> ExprAnswer {
    let Some(policies) = policy.per_release() else {
        return evaluate_under_policy(node, services, policy);
    };
    let lexer = services.lexer;
    services.nested_runs = Some(Vec::new());
    let answer = unanimous_answer(node, services, policies);
    services.nested_runs = None;
    services.lexer = lexer;
    answer
}

/// [`evaluate_expression`] under each release's policy, each from the state
/// the walk started in: the first release with no value stops the walk,
/// and values or writes that differ decline. The state ends as the
/// releases agree it ends.
fn unanimous_answer(
    node: &ExprNode,
    services: &mut ExprServices<'_>,
    policies: [FoldPolicy; 5],
) -> ExprAnswer {
    let start = services.state.clone();
    let mut agreed: Option<(ExprAnswer, EvaluationState)> = None;
    for release in policies {
        services.state.clone_from(&start);
        services.lexer = tcl_lexer::LexerConfig::for_profile(release.dialect);
        let answer = evaluate_under_policy(node, services, release);
        if matches!(answer, ExprAnswer::Pending | ExprAnswer::Declined(_)) {
            return answer;
        }
        match &agreed {
            None => agreed = Some((answer, services.state.clone())),
            Some((first, state)) if *first == answer && state == &*services.state => {}
            Some(_) => {
                return ExprAnswer::Declined(DeclineReason::ReleaseAmbiguous(Axis::NumeralGrammar));
            }
        }
    }
    agreed.map_or(ExprAnswer::Pending, |(answer, state)| {
        *services.state = state;
        answer
    })
}

/// Whether `node` may be a lone number in parentheses that prints another
/// spelling: compiled `expr {(0x10)}` is `0x10` under tclsh 8.5 to 9.1, and
/// `expr {0x10}` is `16`. The result of an `expr` command has it as a word
/// ([`tcl_syntax::expr::parser::keep_grouped_spellings`]); any other tree has
/// no parentheses, but the number does not start the text.
pub(crate) fn may_keep_its_spelling(node: &ExprNode) -> bool {
    if keeps_a_grouped_spelling(node) {
        return true;
    }
    let (ExprNode::Literal { text, start, .. } | ExprNode::String { text, start, .. }) = node
    else {
        return false;
    };
    let spelling = text.trim_matches(['"', '{', '}']);
    *start > 0 && parse_literal(spelling).is_some_and(|value| format_tcl_value(&value) != spelling)
}

/// Whether a result of `node` is a constant that a release may return as it
/// was written: one in parentheses, or any where the choice converts none.
fn keeps_a_grouped_spelling(node: &ExprNode) -> bool {
    fn any_respelled(node: &ExprNode, converted: bool) -> bool {
        match node {
            ExprNode::CompiledWord { text, .. } => tcl_syntax::expr::parser::is_respelled(text),
            ExprNode::Literal { text, .. } | ExprNode::String { text, .. } => {
                !converted
                    && tcl_syntax::expr::parser::is_respelled(text.trim_matches(['"', '{', '}']))
            }
            ExprNode::Ternary {
                true_branch,
                false_branch,
                ..
            } => [true_branch, false_branch]
                .into_iter()
                .any(|branch| any_respelled(branch, converted)),
            _ => false,
        }
    }
    any_respelled(node, !node.is_computed())
}

fn evaluate_under_policy(
    node: &ExprNode,
    services: &mut ExprServices<'_>,
    policy: FoldPolicy,
) -> ExprAnswer {
    services.configure(policy);
    if !operators_in_release(node, policy) || may_keep_its_spelling(node) {
        return ExprAnswer::Declined(DeclineReason::WrongRepresentation);
    }
    if let Err(reason) = services.budget.charge_work(node_count(node)) {
        return ExprAnswer::Declined(reason);
    }
    let value = match tcl_syntax::expr::eval(node, services) {
        Ok(value) => value,
        Err(ExprStop::Pending) => return ExprAnswer::Pending,
        Err(ExprStop::Declined(reason)) => return ExprAnswer::Declined(reason),
        Err(ExprStop::Ended) => {
            return services.ended.take().map_or(
                ExprAnswer::Declined(DeclineReason::Unsupported),
                |completion| ExprAnswer::Ended(Box::new(completion)),
            );
        }
    };
    if let Some(reason) = services.stopped {
        return ExprAnswer::Declined(reason);
    }
    if let Some(reason) = services.fold.declined {
        return ExprAnswer::Declined(reason);
    }
    match services.full_value(&value) {
        Ok(value) => ExprAnswer::Value(value),
        Err(reason) => ExprAnswer::Declined(reason),
    }
}

/// Whether division by an integer zero or an invalid remainder of numeric
/// literals completes with a proven error.
pub(crate) fn literal_arithmetic_raises(node: &ExprNode, policy: FoldPolicy) -> bool {
    fn literal_text(node: &ExprNode) -> Option<&str> {
        let operand = match node {
            ExprNode::Unary {
                op: UnaryOp::Pos | UnaryOp::Neg,
                operand,
            } => operand.as_ref(),
            _ => node,
        };
        match operand {
            ExprNode::Literal { text, .. } => Some(text),
            _ => None,
        }
    }

    let ExprNode::Binary {
        op: op @ (BinOp::Div | BinOp::Mod),
        left,
        right,
    } = node
    else {
        return false;
    };
    let (Some(left_text), Some(right_text)) = (literal_text(left), literal_text(right)) else {
        return false;
    };
    let mut budget = Budget::evaluation();
    if budget
        .charge_work(
            u64::try_from(left_text.len().saturating_add(right_text.len())).unwrap_or(u64::MAX),
        )
        .is_err()
    {
        return false;
    }
    if *op == BinOp::Mod
        && policy
            .dialect
            .is_some_and(tcl_dialect::DialectProfile::is_irules)
    {
        use tcl_syntax::number::{Number, ParseFlags, parse_whole_with};

        // iRules inherits the Tcl core remainder operator, which requires
        // integer operands. The literal LOAD-2 probes corroborate the error
        // for floats in either position. Unary signs preserve numeric kind.
        let flags = ParseFlags::for_syntax(policy.numbers_or_inferred());
        let invalid_remainder = match (
            parse_whole_with(left_text, flags),
            parse_whole_with(right_text, flags),
        ) {
            (Some(Number::Double(value)), Some(Number::Int(_)))
            | (Some(Number::Int(_)), Some(Number::Double(value))) => value.is_finite(),
            (Some(Number::Double(left)), Some(Number::Double(right))) => {
                left.is_finite() && right.is_finite()
            }
            _ => false,
        };
        if invalid_remainder {
            return true;
        }
    }
    let inputs = tcl_registry::value_transfer::LiteralInputs::new("", None, &[], policy.dialect);
    let mut state =
        EvaluationState::new(tcl_registry::value_transfer::NestedPolicy::EffectFreeOnly);
    let mut services = ExprServices::new(&inputs, &mut state, &mut budget);
    matches!(evaluate_expression(node, &mut services, policy), ExprAnswer::Ended(completion)
        if matches!(*completion, CompletionOutcome::Error { .. }))
}

/// Possible results of a successful evaluation. A known truth can coexist
/// with an error on a different path through the expression.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExpressionSuccess {
    Unknown,
    Truth(bool),
    NoValue,
}

impl ExpressionSuccess {
    pub(crate) fn as_condition(self, node: &ExprNode, policy: FoldPolicy) -> Self {
        match self {
            Self::Unknown => constant_condition(node, policy).map_or(self, Self::Truth),
            _ => self,
        }
    }

    pub(crate) fn truth(self) -> Option<bool> {
        match self {
            Self::Truth(value) => Some(value),
            _ => None,
        }
    }

    pub(crate) fn either(self, other: Self) -> Self {
        if self == Self::NoValue {
            other
        } else if other == Self::NoValue || self == other {
            self
        } else {
            Self::Unknown
        }
    }

    pub(crate) fn negate(self) -> Self {
        match self {
            Self::Truth(value) => Self::Truth(!value),
            _ => self,
        }
    }
}

// Edge refinement: what a branch condition's outcome proves

/// One place's fact on one edge of a branch: what the condition's outcome
/// along the edge proves about it, in one domain
/// (`docs/design/compiler/value-transfers.md` § *Predicate refinement*).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PlaceFact {
    /// The place as the condition names it: the variable an operand reads,
    /// or the word an existence query asks about.
    pub(crate) place: String,
    /// The domain the fact narrows.
    pub(crate) domain: FactDomain,
    /// The fact in the domain's view: an exact value or a finite set of
    /// them for the value domain, a domain fact for every other.
    pub(crate) fact: FactView,
}

impl PlaceFact {
    /// `place` holds exactly `value`.
    fn exact(place: &str, value: &str) -> Self {
        Self {
            place: place.to_owned(),
            domain: FactDomain::ExactValue,
            fact: FactView::Exact(ExactValue::from_literal(value), None),
        }
    }

    /// `place` holds `fact` in `domain`.
    fn domain(place: &str, domain: FactDomain, fact: DomainFact) -> Self {
        Self {
            place: place.to_owned(),
            domain,
            fact: FactView::Domain(fact),
        }
    }

    /// `place`'s existence is `fact`.
    fn existence(place: &str, fact: Existence) -> Self {
        Self::domain(place, FactDomain::Existence, DomainFact::Existence(fact))
    }
}

/// The facts one condition states on its true and on its false edge.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct EdgeFacts {
    /// What the condition holding proves.
    pub(crate) on_true: Vec<PlaceFact>,
    /// What the condition failing proves.
    pub(crate) on_false: Vec<PlaceFact>,
}

impl EdgeFacts {
    /// `facts` on the true edge alone.
    fn when_true(facts: Vec<PlaceFact>) -> Self {
        Self {
            on_true: facts,
            on_false: Vec::new(),
        }
    }

    /// `facts` on the false edge alone.
    fn when_false(facts: Vec<PlaceFact>) -> Self {
        Self {
            on_true: Vec::new(),
            on_false: facts,
        }
    }
}

/// What the condition-tree transfer reads beside the tree: the registry an
/// existence query or a `string is` test resolves against, the document's
/// lexer configuration its substitutions are split under, the fold policy
/// whose numeral grammar decides whether `==` compares numbers, and whether
/// a command head still denotes the registry's command.
#[derive(Clone, Copy)]
pub(crate) struct ConditionReading<'a> {
    /// The registry the condition's commands resolve against.
    pub(crate) registry: &'a tcl_registry::CommandRegistry,
    /// The document's lexer configuration.
    pub(crate) config: tcl_lexer::LexerConfig,
    /// The target's fold policy.
    pub(crate) policy: FoldPolicy,
    /// Whether the module leaves a command head denoting the registry's
    /// command, which a `string is` test asks of `string`.
    pub(crate) trusted: &'a dyn Fn(&str) -> bool,
}

/// The `Selection` transfer of a branch condition over its tree: per edge,
/// what the condition's outcome proves about the places it reads
/// (`docs/design/compiler/value-transfers.md` § *Predicate refinement*, the
/// per-shape table). `eq` proves its literal on the true edge and `ne` on
/// the false one; `==` and `!=` do the same where the literal is no number
/// under the target's numeral grammar, which makes the comparison a string
/// one, and otherwise prove a number — the point when it is an integer —
/// and never the string; `<`, `<=`, `>` and `>=` against an integer prove
/// the half-line an integer value lies on, on each edge; `in` and `ni`
/// prove the list's finite set; a
/// `string is` test proves the type its members share, an existence query
/// the place's existence; `!` swaps the edges, `C1 && C2` proves both
/// true-edge answers on its true edge and `C1 || C2` both false-edge
/// answers on its false edge — `C1`'s only when `C2`, which runs after it,
/// changes no place ([`changes_no_place`]). The variable must be one plain
/// local operand and the other side a literal: `$x` alone, `$x eq $y`, an
/// element and a qualified name prove nothing.
pub(crate) fn condition_edge_facts(node: &ExprNode, reading: ConditionReading<'_>) -> EdgeFacts {
    match node {
        ExprNode::Unary {
            op: UnaryOp::Not | UnaryOp::WordNot,
            operand,
        } => {
            let EdgeFacts { on_true, on_false } = condition_edge_facts(operand, reading);
            EdgeFacts {
                on_true: on_false,
                on_false: on_true,
            }
        }
        // The right operand runs after the left one, so the left operand's
        // facts reach the edge only when the right one changes no place.
        ExprNode::Binary {
            op: BinOp::And | BinOp::WordAnd,
            left,
            right,
        } => {
            let mut on_true = condition_edge_facts(right, reading).on_true;
            if changes_no_place(right, reading) {
                on_true.extend(condition_edge_facts(left, reading).on_true);
            }
            EdgeFacts::when_true(on_true)
        }
        ExprNode::Binary {
            op: BinOp::Or | BinOp::WordOr,
            left,
            right,
        } => {
            let mut on_false = condition_edge_facts(right, reading).on_false;
            if changes_no_place(right, reading) {
                on_false.extend(condition_edge_facts(left, reading).on_false);
            }
            EdgeFacts::when_false(on_false)
        }
        ExprNode::Binary { op, left, right } => comparison_facts(*op, left, right, reading),
        ExprNode::Command { text, .. } => trusted_existence_query(text, reading).map_or_else(
            || EdgeFacts::when_true(string_is_fact(text, reading).into_iter().collect()),
            |(name, kind)| query_facts(&name, kind),
        ),
        _ => EdgeFacts::default(),
    }
}

/// What a condition says of one place's binding: [`changes_no_place`], and
/// whether [`condition_edge_facts`] proves the place bound on each edge.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PlaceBinding {
    /// Evaluating the condition changes no place.
    pub(crate) stable: bool,
    /// The place is bound where the condition is true.
    pub(crate) on_true: bool,
    /// The place is bound where the condition is false.
    pub(crate) on_false: bool,
}

/// [`PlaceBinding`] of one place over the nodes of one expression, each
/// derived once. A walk asks at every operator of a `&&` or `||` chain, and
/// each answer is made of the operands' (#2963).
pub(crate) struct PlaceBindings<'a> {
    name: &'a str,
    reading: ConditionReading<'a>,
    /// By node address: the expression outlives the walk that asks.
    known: std::cell::RefCell<rustc_hash::FxHashMap<usize, PlaceBinding>>,
}

impl<'a> PlaceBindings<'a> {
    pub(crate) fn new(name: &'a str, reading: ConditionReading<'a>) -> Self {
        Self {
            name,
            reading,
            known: std::cell::RefCell::default(),
        }
    }

    pub(crate) fn of(&self, node: &ExprNode) -> PlaceBinding {
        let key = std::ptr::from_ref(node) as usize;
        if let Some(&known) = self.known.borrow().get(&key) {
            return known;
        }
        let binding = self.derive(node);
        self.known.borrow_mut().insert(key, binding);
        binding
    }

    fn derive(&self, node: &ExprNode) -> PlaceBinding {
        match node {
            ExprNode::Unary {
                op: UnaryOp::Not | UnaryOp::WordNot,
                operand,
            } => {
                let operand = self.of(operand);
                PlaceBinding {
                    stable: operand.stable,
                    on_true: operand.on_false,
                    on_false: operand.on_true,
                }
            }
            ExprNode::Binary {
                op: op @ (BinOp::And | BinOp::WordAnd | BinOp::Or | BinOp::WordOr),
                left,
                right,
            } => {
                let (left, right) = (self.of(left), self.of(right));
                let both = |left: bool, right_edge: bool| right_edge || (right.stable && left);
                let and = matches!(op, BinOp::And | BinOp::WordAnd);
                PlaceBinding {
                    stable: left.stable && right.stable,
                    on_true: and && both(left.on_true, right.on_true),
                    on_false: !and && both(left.on_false, right.on_false),
                }
            }
            _ => {
                let binds = |facts: Vec<PlaceFact>| {
                    facts.into_iter().any(|fact| {
                        fact.place == self.name
                            && matches!(
                                fact.fact,
                                FactView::Domain(DomainFact::Existence(Existence::Bound(_)))
                            )
                    })
                };
                let facts = condition_edge_facts(node, self.reading);
                PlaceBinding {
                    stable: changes_no_place(node, self.reading),
                    on_true: binds(facts.on_true),
                    on_false: binds(facts.on_false),
                }
            }
        }
    }
}

pub(crate) fn trusted_existence_query(
    text: &str,
    reading: ConditionReading<'_>,
) -> Option<(String, crate::existence_query::ExistenceKind)> {
    let (head, _) =
        crate::value_shapes::parse_command_substitution_with_config(text, reading.config)?;
    if !(reading.trusted)(&head) {
        return None;
    }
    crate::existence_query::in_text(text, reading.registry, reading.config)
}

/// The boolean result of a context-free expression, when it can be folded
/// under the target's rules. Command and function bindings are unavailable.
pub(crate) fn constant_condition(node: &ExprNode, policy: FoldPolicy) -> Option<bool> {
    constant_condition_at(node, policy, 0)
}

fn constant_condition_at(node: &ExprNode, policy: FoldPolicy, depth: u32) -> Option<bool> {
    if crate::depth_guard::MAX_EXPR_NODE_DEPTH.exceeded(depth) {
        return None;
    }
    if node.is_constant() {
        return match eval_tcl_expr_with_policy(node, &Env::new(), policy)? {
            TclValue::Float(f) if f.is_nan() => None,
            value => Some(value.is_truthy()),
        };
    }
    // A known guard can select a constant result without evaluating the
    // unreachable operand. Unknown effects in any selected operand still
    // prevent a decision.
    let nested = |operand| constant_condition_at(operand, policy, depth + 1);
    match node {
        ExprNode::Binary { op, left, right } => {
            if matches!(op, BinOp::WordAnd | BinOp::WordOr) && !policy.is_irules {
                return None;
            }
            let required = short_circuit_rhs(*op)?;
            let left = nested(left)?;
            if left == required {
                nested(right)
            } else {
                Some(left)
            }
        }
        ExprNode::Unary {
            op: UnaryOp::Not,
            operand,
        } => nested(operand).map(|value| !value),
        ExprNode::Ternary {
            condition,
            true_branch,
            false_branch,
        } => nested(if nested(condition)? {
            true_branch
        } else {
            false_branch
        }),
        _ => None,
    }
}

/// The expectation imposed on the left operand by reaching the right.
pub(crate) const fn short_circuit_rhs(op: BinOp) -> Option<bool> {
    match op {
        BinOp::And | BinOp::WordAnd => Some(true),
        BinOp::Or | BinOp::WordOr => Some(false),
        _ => None,
    }
}

/// Whether evaluating `node` changes no place: every command it substitutes
/// is an existence query over a name that runs no command, and no operand
/// substitutes a command of its own. A math function may be a procedure,
/// and an unparsed operand may be anything, so neither is.
pub(crate) fn changes_no_place(node: &ExprNode, reading: ConditionReading<'_>) -> bool {
    match node {
        ExprNode::Command { text, .. } => {
            trusted_existence_query(text, reading).is_some_and(|(name, _)| !name.contains('['))
        }
        ExprNode::Binary { left, right, .. } => {
            changes_no_place(left, reading) && changes_no_place(right, reading)
        }
        ExprNode::Unary { operand, .. } => changes_no_place(operand, reading),
        ExprNode::Ternary {
            condition,
            true_branch,
            false_branch,
        } => [condition, true_branch, false_branch]
            .iter()
            .all(|operand| changes_no_place(operand, reading)),
        ExprNode::Literal { .. } => true,
        ExprNode::Var { text, .. }
        | ExprNode::String { text, .. }
        | ExprNode::CompiledWord { text, .. } => !text.contains('['),
        ExprNode::Call { .. } | ExprNode::Raw { .. } => false,
    }
}

/// The places one existence query states a fact about, on its true and on
/// its false edge. `info exists` of a whole place binds it on the true
/// edge, as either kind, and unbinds it on the false edge; of a literal
/// element it binds the element as a scalar and its array as an array on
/// the true edge and unbinds the element on the false edge; of an element
/// under a computed key it binds the array, when the base is a bareword,
/// on the true edge. `array exists` of a whole place binds it as an array
/// on the true edge and states nothing on the false edge, where the place
/// may be a scalar or absent; of an element it states nothing.
fn query_facts(name: &str, kind: crate::existence_query::ExistenceKind) -> EdgeFacts {
    use crate::existence_query::ExistenceKind;
    use tcl_registry::value_transfer::BindingKind;
    let computed = name.contains('$') || name.contains('[');
    let base = crate::sccp::place_base(name);
    match kind {
        _ if computed => match (
            kind,
            crate::naming::element_key(name).map(crate::naming::ElementKey::array),
        ) {
            (ExistenceKind::AnyVariable, Some(base)) => {
                EdgeFacts::when_true(vec![PlaceFact::existence(
                    base,
                    Existence::Bound(BindingKind::Array),
                )])
            }
            _ => EdgeFacts::default(),
        },
        ExistenceKind::AnyVariable if base == name => EdgeFacts {
            on_true: vec![PlaceFact::existence(
                name,
                Existence::Bound(BindingKind::Either),
            )],
            on_false: vec![PlaceFact::existence(name, Existence::Unbound)],
        },
        ExistenceKind::AnyVariable => EdgeFacts {
            on_true: vec![
                PlaceFact::existence(name, Existence::Bound(BindingKind::Scalar)),
                PlaceFact::existence(base, Existence::Bound(BindingKind::Array)),
            ],
            on_false: vec![PlaceFact::existence(name, Existence::Unbound)],
        },
        ExistenceKind::Array if base == name => EdgeFacts::when_true(vec![PlaceFact::existence(
            name,
            Existence::Bound(BindingKind::Array),
        )]),
        ExistenceKind::Array => EdgeFacts::default(),
    }
}

/// The facts a comparison of one plain local variable with a literal
/// proves: `eq`'s and `ne`'s exact value, `==`'s and `!=`'s exact value or
/// number ([`equality_facts`]), the half-line of an ordered comparison with
/// an integer ([`ordering_facts`]), and the finite set of `in`'s and `ni`'s
/// list ([`membership_facts`]). A comparison reads either side as the
/// variable, an ordered one turned round when the literal comes first
/// ([`turned_round`]); membership asks whether the variable is in the list,
/// never the reverse.
fn comparison_facts(
    op: BinOp,
    left: &ExprNode,
    right: &ExprNode,
    reading: ConditionReading<'_>,
) -> EdgeFacts {
    let config = reading.config;
    let operands = variable_operand(left, config)
        .zip(literal_operand(right))
        .map(|(place, literal)| (op, place, literal))
        .or_else(|| {
            let turned = turned_round(op)?;
            literal_operand(left)
                .zip(variable_operand(right, config))
                .map(|(literal, place)| (turned, place, literal))
        });
    let Some((op, place, literal)) = operands else {
        return EdgeFacts::default();
    };
    match op {
        BinOp::StrEq => EdgeFacts::when_true(vec![PlaceFact::exact(&place, &literal)]),
        BinOp::StrNe => EdgeFacts::when_false(vec![PlaceFact::exact(&place, &literal)]),
        BinOp::Eq => EdgeFacts::when_true(equality_facts(&place, &literal, reading.policy)),
        BinOp::Ne => EdgeFacts::when_false(equality_facts(&place, &literal, reading.policy)),
        BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
            ordering_facts(op, &place, &literal, reading.policy)
        }
        BinOp::In => EdgeFacts::when_true(membership_facts(&place, &literal, reading.policy)),
        BinOp::Ni => EdgeFacts::when_false(membership_facts(&place, &literal, reading.policy)),
        _ => EdgeFacts::default(),
    }
}

/// The comparison `L op R` read as `R op' L`: an equality as it is, an
/// ordered comparison turned round (`5 < $x` is `$x > 5`); `in` and `ni`,
/// which ask about their left operand, never.
fn turned_round(op: BinOp) -> Option<BinOp> {
    match op {
        BinOp::StrEq | BinOp::StrNe | BinOp::Eq | BinOp::Ne => Some(op),
        BinOp::Lt => Some(BinOp::Gt),
        BinOp::Le => Some(BinOp::Ge),
        BinOp::Gt => Some(BinOp::Lt),
        BinOp::Ge => Some(BinOp::Le),
        _ => None,
    }
}

/// What an ordered comparison of `x` with an integer numeral proves on each
/// edge: the half-line `x` lies on when it is an integer. `$x < 5` holding
/// puts an integer `x` at 4 or below, and failing at 5 or above, the false
/// edge reading the operator's inverse ([`BinOp::inverse`]). The range is
/// conditional on the value being an integer: a value that is not compares
/// as a double (`2.5`, NaN, which fails every ordered comparison) or as a
/// string (`abc`, `end`), and an integer interval says nothing of it, so a
/// consumer that reads a value that may be no integer as one reads past the
/// fact. A literal that is no integer under the target's numeral grammar
/// proves nothing: a word, `true` and `false` among them, which a
/// comparison reads as a string; a double; a bignum; a leading zero the
/// target's release leaves open. A bound at the edge of the 64-bit range
/// saturates, one value wide, rather than wrapping.
fn ordering_facts(op: BinOp, place: &str, literal: &str, policy: FoldPolicy) -> EdgeFacts {
    let numbers = policy.numbers.unwrap_or_default();
    let Operand::Num(TclValue::Int(bound)) =
        classify_operand(&FoldValue::Str(literal.to_owned()), policy.octal, numbers)
    else {
        return EdgeFacts::default();
    };
    let half_line = |op: BinOp| {
        let (lo, hi) = match op {
            BinOp::Lt => (None, Some(bound.saturating_sub(1))),
            BinOp::Le => (None, Some(bound)),
            BinOp::Gt => (Some(bound.saturating_add(1)), None),
            BinOp::Ge => (Some(bound), None),
            _ => return Vec::new(),
        };
        vec![PlaceFact::domain(
            place,
            FactDomain::Range,
            DomainFact::Range { lo, hi },
        )]
    };
    EdgeFacts {
        on_true: half_line(op),
        on_false: op.inverse().map_or_else(Vec::new, half_line),
    }
}

/// What `$x == LIT` holding proves. A literal that is no number under the
/// target's numeral grammar makes the comparison a string one, so `x` is
/// exactly `LIT`; a number makes it a numeric one, so `x` is a number equal
/// to it — the integer point when `LIT` is an integer — whose string may be
/// any spelling of it (`1.0`, ` 1`, `01`), so never `LIT`. A leading-zero
/// literal whose reading the target's release leaves open proves nothing,
/// and neither does a NaN, which equals nothing.
fn equality_facts(place: &str, literal: &str, policy: FoldPolicy) -> Vec<PlaceFact> {
    let numbers = policy.numbers.unwrap_or_default();
    match classify_operand(&FoldValue::Str(literal.to_owned()), policy.octal, numbers) {
        Operand::Str => vec![PlaceFact::exact(place, literal)],
        Operand::Num(TclValue::Float(f)) if f.is_nan() => Vec::new(),
        Operand::Num(value) => {
            let mut facts = vec![PlaceFact::domain(
                place,
                FactDomain::Type,
                DomainFact::Type {
                    intrep: Some(tcl_registry::TclType::Numeric),
                    shape: None,
                },
            )];
            if let TclValue::Int(point) = value {
                facts.push(PlaceFact::domain(
                    place,
                    FactDomain::Range,
                    DomainFact::Range {
                        lo: Some(point),
                        hi: Some(point),
                    },
                ));
            }
            facts
        }
        Operand::Ambiguous => Vec::new(),
    }
}

/// What `$x in LIST` holding proves: `x` is one of the list's elements, as
/// the target's list rules split it — a finite set, compared as strings. A
/// list with no element, or more than the lattice holds as a set, proves
/// nothing.
fn membership_facts(place: &str, list: &str, policy: FoldPolicy) -> Vec<PlaceFact> {
    let mut members: Vec<String> = Vec::new();
    for element in split_tcl_list(list, policy.word_rules) {
        if !members.contains(&element) {
            members.push(element);
        }
    }
    match members.as_slice() {
        [] => Vec::new(),
        [one] => vec![PlaceFact::exact(place, one)],
        _ if members.len() > crate::analyses::MAX_CONSTSET_SIZE => Vec::new(),
        _ => vec![PlaceFact {
            place: place.to_owned(),
            domain: FactDomain::ExactValue,
            fact: FactView::Finite(
                members
                    .iter()
                    .map(|member| ExactValue::from_literal(member))
                    .collect(),
                None,
            ),
        }],
    }
}

/// The true edge of `[string is CLASS ?-strict? $x]`: the type every value
/// the test accepts belongs to
/// ([`tcl_registry::commands::tcl::string_is_member_type`]), for the one
/// variable the test's last word reads. Every other word is literal, and
/// the head is the registry's command the module has not rebound.
fn string_is_fact(text: &str, reading: ConditionReading<'_>) -> Option<PlaceFact> {
    let inner = text.strip_prefix('[')?.strip_suffix(']')?;
    let commands = crate::ir_helpers::tokenise_command_words(inner, reading.config);
    let [words] = commands.as_slice() else {
        return None;
    };
    let (head, args) = words.split_first()?;
    let head = head.literal()?;
    let (value, options) = args.split_last()?;
    if value.expanded || !(reading.trusted)(head) {
        return None;
    }
    let place = variable_name(&value.raw, reading.config)?;
    let mut texts: Vec<&str> = options
        .iter()
        .map(crate::ir_helpers::CommandWord::literal)
        .collect::<Option<_>>()?;
    texts.push(&value.text);
    let operation = reading
        .registry
        .resolve_invocation(head, &texts, reading.registry.own_surface_query())?
        .semantics
        .operation;
    if operation
        != tcl_registry::SemanticOperationId::Intrinsic(tcl_registry::IntrinsicId::StringIs)
    {
        return None;
    }
    let member = tcl_registry::commands::tcl::string_is_member_type(texts.get(1..)?)?;
    Some(PlaceFact::domain(
        place,
        FactDomain::Type,
        DomainFact::Type {
            intrep: Some(member),
            shape: None,
        },
    ))
}

/// The plain local variable an operand reads whole: a `$x` or `${x}`
/// reference, or the flattened `switch` subject that carries one as `Raw`
/// text. A qualified name or an array element is no plain local.
fn variable_operand(node: &ExprNode, config: tcl_lexer::LexerConfig) -> Option<String> {
    match node {
        ExprNode::Var { text, .. } | ExprNode::Raw { text } => {
            variable_name(text, config).map(str::to_owned)
        }
        _ => None,
    }
}

/// The plain local name a `$x` or `${x}` spelling reads.
fn variable_name(text: &str, config: tcl_lexer::LexerConfig) -> Option<&str> {
    crate::value_transfer::whole_variable_operand(text, config)
        .filter(|name| !name.is_empty() && !name.contains("::") && !name.contains('('))
}

/// The value an operand's literal spelling holds: a bare literal's text, a
/// string operand's body where it is its value in every dialect
/// ([`tcl_syntax::expr::fixed_string_operand`]), or a compiled word's value
/// when it was braced or substitutes nothing.
fn literal_operand(node: &ExprNode) -> Option<String> {
    match node {
        ExprNode::Literal { text, .. } => Some(text.clone()),
        ExprNode::String { text, .. } => {
            tcl_syntax::expr::fixed_string_operand(text).map(str::to_owned)
        }
        ExprNode::CompiledWord { text, braced } => {
            (*braced || !text.contains(['$', '[', '\\'])).then(|| text.clone())
        }
        _ => None,
    }
}

// Tests

#[cfg(test)]
mod tests {
    /// Reference-interpreter regressions (tclsh 8.6/9.0 verified): exact
    /// bignum↔double comparison folds, the `**` base collapses for bignum
    /// exponents, and NaN branch conditions declining.
    #[test]
    fn adversarial_fold_regressions() {
        // C compares a bignum and a double EXACTLY — never through the
        // bignum's rounded double view.
        assert_eq!(
            eval_str("18446744073709551617 == 1.8446744073709552e19"),
            Some(TclValue::Int(0)),
            "exact compare: 2^64+1 != its rounded double"
        );
        assert_eq!(
            eval_str("18446744073709551617 > 1.8446744073709552e19"),
            Some(TclValue::Int(1))
        );
        assert_eq!(eval_str("10**308 == 1e308"), Some(TclValue::Int(0)));
        assert_eq!(eval_str("(2**1024) == inf"), Some(TclValue::Int(0)));
        // 0/±1 base collapses precede the negative-bignum-exponent rule.
        assert_eq!(
            eval_str("0**(-(2**64))"),
            None,
            "0 ** -big is a runtime domain error — never fold"
        );
        assert_eq!(eval_str("1**(-(2**64))"), Some(TclValue::Int(1)));
        assert_eq!(eval_str("(-1)**(-(2**64))"), Some(TclValue::Int(1)));
        assert_eq!(eval_str("(-1)**(-(2**64)-1)"), Some(TclValue::Int(-1)));
    }

    use super::*;
    use crate::expr_parser::parse_expr;

    /// [`PlaceBindings`] is [`condition_edge_facts`] and [`changes_no_place`]
    /// read for one place, whatever the operators around them.
    #[test]
    fn place_bindings_agree_with_the_edge_facts() {
        let registry = tcl_registry::default_registry();
        let trusted = |_: &str| true;
        let reading = ConditionReading {
            registry,
            config: tcl_lexer::LexerConfig::default(),
            policy: FoldPolicy::from_registry(registry),
            trusted: &trusted,
        };
        let leaves = [
            "[info exists a]",
            "![info exists a]",
            "[info exists a(k)]",
            "[info exists a($k)]",
            "[array exists a]",
            "[info exists b]",
            "[f]",
            "$a",
            "$a == 1",
            "[string is integer $a]",
        ];
        let mut conditions: Vec<String> = leaves.iter().map(|&leaf| leaf.to_owned()).collect();
        for op in ["&&", "||", "=="] {
            for left in leaves {
                for right in leaves {
                    conditions.push(format!("({left}) {op} ({right})"));
                    conditions.push(format!("!(({left}) {op} ({right})) && [info exists b]"));
                    conditions.push(format!("$c ? ({left}) : ({right})"));
                }
            }
        }
        let bound = |facts: &[PlaceFact], name: &str| {
            facts.iter().any(|fact| {
                fact.place == name
                    && matches!(
                        fact.fact,
                        FactView::Domain(DomainFact::Existence(Existence::Bound(_)))
                    )
            })
        };
        let mut proved = 0;
        for condition in &conditions {
            let expr = parse_expr(condition, None);
            let facts = condition_edge_facts(&expr, reading);
            for name in ["a", "a(k)", "b"] {
                let expected = PlaceBinding {
                    stable: changes_no_place(&expr, reading),
                    on_true: bound(&facts.on_true, name),
                    on_false: bound(&facts.on_false, name),
                };
                let bindings = PlaceBindings::new(name, reading);
                assert_eq!(bindings.of(&expr), expected, "{condition} for {name}");
                proved += usize::from(expected.on_true) + usize::from(expected.on_false);
            }
        }
        assert!(proved > 100, "{proved}");
    }

    /// tclsh 8.4.20–9.1.0: `ParseBoolean` matches a word untrimmed
    /// (`if {"yes "} {}` is `expected boolean value but got "yes "`); a
    /// number still skips its surrounding whitespace.
    #[test]
    fn an_integer_operand_reads_a_boolean_word_untrimmed() {
        let read = |text| parse_integer_operand_with_policy(text, FoldPolicy::default());
        assert_eq!(read("yes"), Some(TclValue::Int(1)));
        assert_eq!(read("yes "), None);
        assert_eq!(read(" true"), None);
        assert_eq!(read(" 7 "), Some(TclValue::Int(7)));
    }

    /// #2431: the release-less `tcl` profile folds what every release folds
    /// alike, and nothing a release reads apart: `**` and `in` arrive in
    /// 8.5, `lt` in 9.0, `0o17` and `1_000` are 9.0 numerals.
    #[test]
    fn a_release_less_profile_folds_only_what_every_release_agrees_on() {
        let tcl = tcl_dialect::DialectProfile::plain_tcl();
        let fold =
            |text| eval_tcl_expr_in_dialect(&parse_expr(text, Some("tcl")), &Env::new(), tcl);
        assert_eq!(fold("1 + 2"), Some(TclValue::Int(3)));
        for text in [
            "2**3",
            "0o17 + 1",
            "1_000 + 1",
            "\"a\" in {a b}",
            "\"a\" lt \"b\"",
        ] {
            assert_eq!(fold(text), None, "{text}");
        }
    }

    // evaluate_expr_with_constants

    #[test]
    fn evaluate_expr_integer() {
        let mut env = Env::new();
        env.insert("x".into(), EnvValue::Int(5));
        assert_eq!(
            evaluate_expr_with_constants(&parse_expr("$x + 3", None), &env, FoldPolicy::default()),
            Some(8)
        );
    }

    #[test]
    fn evaluate_expr_integer_valued_float() {
        assert_eq!(
            evaluate_expr_with_constants(
                &parse_expr("6.0 / 2", None),
                &Env::new(),
                FoldPolicy::default()
            ),
            Some(3)
        );
    }

    #[test]
    fn evaluate_expr_fractional_float_none() {
        assert_eq!(
            evaluate_expr_with_constants(
                &parse_expr("1.5", None),
                &Env::new(),
                FoldPolicy::default()
            ),
            None
        );
    }

    /// A string binding is decoded as Tcl reads a literal: a boolean word is
    /// 1 or 0, an integer's text is the integer.
    #[test]
    fn evaluate_expr_decodes_a_string_binding() {
        let mut env = Env::new();
        env.insert("flag".into(), EnvValue::Str("true".into()));
        env.insert("n".into(), EnvValue::Str("42".into()));
        let value = |text: &str| {
            evaluate_expr_with_constants(&parse_expr(text, None), &env, FoldPolicy::default())
        };
        assert_eq!(value("$flag"), Some(1));
        assert_eq!(value("$n + 1"), Some(43));
    }

    #[test]
    fn saturating_f64_to_i64_in_range_and_saturates() {
        // In-range integral floats convert exactly.
        assert_eq!(saturating_f64_to_i64(0.0), 0);
        assert_eq!(saturating_f64_to_i64(42.0), 42);
        assert_eq!(saturating_f64_to_i64(-42.0), -42);
        // `-0.0` normalises to 0 (tclsh `int(-0.0)` == 0), not "-0".
        assert_eq!(saturating_f64_to_i64(-0.0), 0);
        // Out-of-range magnitudes saturate by sign, as an `as i64` cast
        // does.
        assert_eq!(saturating_f64_to_i64(1e30), i64::MAX);
        assert_eq!(saturating_f64_to_i64(-1e30), i64::MIN);
    }

    /// The half-line an ordered comparison with an integer proves, on each
    /// edge: the false edge reads the operator's inverse (`$x < 5` failing
    /// puts an integer `x` at 5 or above), and a bound at the 64-bit edge
    /// saturates, one value wide, rather than wrapping — `$x < MIN` puts `x`
    /// at `MIN` or below on its true edge, `$x > MAX` at `MAX` or above.
    #[test]
    fn an_ordered_comparison_states_the_half_line_on_each_edge() {
        let range = |facts: &[PlaceFact]| match facts {
            [
                PlaceFact {
                    fact: FactView::Domain(DomainFact::Range { lo, hi }),
                    ..
                },
            ] => Some((*lo, *hi)),
            _ => None,
        };
        let policy = FoldPolicy::default();
        let five = ordering_facts(BinOp::Lt, "x", "5", policy);
        assert_eq!(range(&five.on_true), Some((None, Some(4))));
        assert_eq!(range(&five.on_false), Some((Some(5), None)));
        let at_most = ordering_facts(BinOp::Le, "x", "5", policy);
        assert_eq!(range(&at_most.on_false), Some((Some(6), None)));
        let min = ordering_facts(BinOp::Lt, "x", &i64::MIN.to_string(), policy);
        assert_eq!(range(&min.on_true), Some((None, Some(i64::MIN))));
        assert_eq!(range(&min.on_false), Some((Some(i64::MIN), None)));
        let max = ordering_facts(BinOp::Gt, "x", &i64::MAX.to_string(), policy);
        assert_eq!(range(&max.on_true), Some((Some(i64::MAX), None)));
        assert_eq!(range(&max.on_false), Some((None, Some(i64::MAX))));
        for word in ["true", "false", "2.5", "abc", "18446744073709551616"] {
            let none = ordering_facts(BinOp::Lt, "x", word, policy);
            assert_eq!(none, EdgeFacts::default(), "{word}");
        }
    }

    fn eval_str(expr: &str) -> Option<TclValue> {
        let env = Env::new();
        eval_tcl_expr(&parse_expr(expr, None), &env)
    }

    fn eval_str_env(expr: &str, env: &Env) -> Option<TclValue> {
        eval_tcl_expr(&parse_expr(expr, None), env)
    }

    /// Parse + evaluate using the iRules dialect, which enables
    /// `contains`/`starts_with`/`ends_with`/`equals`/`matches_glob`/
    /// `matches_regex`/`in`/`ni` word operators. Must use the
    /// dialect-threading evaluator, not the bare [`eval_tcl_expr`] — the
    /// word operators parse under any dialect gate, but only actually
    /// *fold* when [`FoldOps::is_irules`] is set, which only
    /// [`eval_tcl_expr_in_dialect`] does.
    fn eval_irules(expr: &str) -> Option<TclValue> {
        let env = Env::new();
        eval_tcl_expr_in_dialect(
            &parse_expr(expr, Some("f5-irules")),
            &env,
            tcl_dialect::DialectProfile::irules(),
        )
    }

    fn eval_irules_env(expr: &str, env: &Env) -> Option<TclValue> {
        eval_tcl_expr_in_dialect(
            &parse_expr(expr, Some("f5-irules")),
            env,
            tcl_dialect::DialectProfile::irules(),
        )
    }

    #[test]
    fn math_functions_fold_only_from_their_introducing_release() {
        let env = Env::new();
        let fold = |expr: &str, dialect: &str| {
            eval_tcl_expr_in_dialect(
                &parse_expr(expr, Some(dialect)),
                &env,
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
            )
        };
        // `min`/`max` are 8.5+: fold from 8.5, decline under 8.4.
        assert_eq!(fold("min(3, 1, 2)", "tcl8.6"), Some(TclValue::Int(1)));
        assert_eq!(fold("min(3, 1, 2)", "tcl8.4"), None);
        // The `is*` classification family is 9.0+.
        assert_eq!(fold("isinf(1.0)", "tcl9.0"), Some(TclValue::Int(0)));
        assert_eq!(fold("isinf(1.0)", "tcl8.6"), None);
        // An 8.4-era function folds everywhere.
        assert_eq!(fold("abs(-5)", "tcl8.4"), Some(TclValue::Int(5)));
    }

    /// The old folder stays within the target's tower, as the route does:
    /// a beyond-wide integer or an infinity, as an operand, a result or in
    /// the middle, folds nothing under an 8.4 runtime or a profile naming
    /// no release. tclsh 8.4: `1 << 70` is 0, `9223372036854775807 + 1`
    /// wraps, `1e308 * 10` and `1e309` raise `floating-point value too large
    /// to represent`, and `18446744073709551616 > 0` raises `integer value
    /// too large to represent`; 8.5 to 9.1 answer
    /// 1180591620717411303424, 9223372036854775808, `Inf`, `Inf` and 1.
    #[test]
    fn the_old_folder_stays_within_the_targets_tower() {
        let env = Env::new();
        let fold = |expr: &str, dialect: &str| {
            let profile =
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile();
            eval_tcl_expr_with_policy(
                &parse_expr(expr, Some(dialect)),
                &env,
                FoldPolicy::for_profile(leading_zero_is_octal(profile), Some(profile)),
            )
        };
        for expr in [
            "1 << 70",
            "(1 << 70) == 0",
            "9223372036854775807 + 1",
            "1e308 * 10",
            "1e308 * 10 > 0",
            "1e309 > 0",
            "18446744073709551616 > 0",
            "-(1 << 70)",
            "abs(1e308 * 10)",
            // A double spelling outside the range raises `ARITH OVERFLOW` /
            // `UNDERFLOW` under tclsh 8.4 (`4.9e-324` as "too large").
            "4.9e-324",
            "1e-400",
            "1e-400 * 1",
            // `i64::MIN % -1` is 0 from 8.5 and a `SIGFPE` that kills tclsh 8.4
            // and jimsh.
            "(-9223372036854775807 - 1) % -1",
        ] {
            for dialect in ["tcl8.4", "f5-irules", "f5-bigip"] {
                assert_eq!(fold(expr, dialect), None, "{dialect}: {expr}");
            }
            assert!(fold(expr, "tcl8.6").is_some(), "tcl8.6: {expr}");
        }
        assert_eq!(fold("1 << 62", "tcl8.4"), Some(TclValue::Int(1 << 62)));
        assert_eq!(fold("1e308 * 1", "tcl8.4"), Some(TclValue::Float(1e308)));
        assert_eq!(
            fold("2.2250738585072014e-308", "tcl8.4"),
            Some(TclValue::Float(f64::MIN_POSITIVE))
        );
        assert_eq!(fold("0e999", "tcl8.4"), Some(TclValue::Float(0.0)));
    }

    /// #2401: `abs(-9223372036854775808)` is `2^63`, which the folder's
    /// wide/double math dispatch cannot carry. It declined by panicking
    /// (`NoBig::from_i64`) under every dialect; it must decline quietly. The
    /// releases disagree on the answer anyway: tclsh 8.5 to 9.1 give
    /// `9223372036854775808`, 8.4 raises `ARITH IOVERFLOW`, and jimsh 0.84
    /// wraps to `-9223372036854775808`.
    #[test]
    fn abs_of_the_most_negative_wide_declines_in_every_dialect() {
        let env = Env::new();
        for dialect in [
            "tcl8.4",
            "tcl8.5",
            "tcl8.6",
            "tcl9.0",
            "tcl9.1",
            "jim",
            "f5-irules",
            "f5-bigip",
        ] {
            let profile =
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile();
            for expr in [
                "abs(-9223372036854775808)",
                "abs(-9223372036854775807 - 1)",
                "abs(abs(-9223372036854775808)) + 1",
                "int(abs(-9223372036854775808))",
                "max(1, abs(-0x8000000000000000))",
            ] {
                let folded = eval_tcl_expr_with_policy(
                    &parse_expr(expr, Some(dialect)),
                    &env,
                    FoldPolicy::for_profile(leading_zero_is_octal(profile), Some(profile)),
                );
                assert_eq!(folded, None, "{dialect}: {expr}");
            }
        }
        assert_eq!(eval_str("abs(-9223372036854775808)"), None);
        assert_eq!(
            eval_str("abs(-9223372036854775807)"),
            Some(TclValue::Int(i64::MAX))
        );
    }

    #[test]
    fn literal_int() {
        assert_eq!(eval_str("42"), Some(TclValue::Int(42)));
        assert_eq!(eval_str("0"), Some(TclValue::Int(0)));
        assert_eq!(eval_str("0x1a"), Some(TclValue::Int(26)));
        assert_eq!(eval_str("0b101"), Some(TclValue::Int(5)));
        assert_eq!(eval_str("0o17"), Some(TclValue::Int(15)));
    }

    #[test]
    fn literal_float() {
        assert_eq!(eval_str("1.5"), Some(TclValue::Float(1.5)));
        assert_eq!(eval_str("2e3"), Some(TclValue::Float(2000.0)));
    }

    #[test]
    fn const_fold_integers_match_tclsh() {
        // The const-folder drives O101 expr-folding, so a divergence from C Tcl
        // is a miscompile. Each (expr, value) pair is verified against
        // tclsh8.6/9.0 via `expr {<expr>}`:
        //   0x1a=26 0b101=5 0o17=15 7/2=3 7%3=1 2**10=1024 3*4+5=17
        //   (3+4)*2=14 10-3-2=5 5>3=1 5==5=1 5!=5=0 abs(-7)=7 max(3,9)=9
        //   min(3,9)=3 (1<<4)=16 (255&15)=15 (5|2)=7 (6^3)=5
        for (expr, want) in [
            ("0x1a", 26),
            ("0b101", 5),
            ("0o17", 15),
            ("7/2", 3),
            ("7%3", 1),
            ("2**10", 1024),
            ("3*4+5", 17),
            ("(3+4)*2", 14),
            ("10-3-2", 5),
            ("5>3", 1),
            ("5==5", 1),
            ("5!=5", 0),
            ("abs(-7)", 7),
            ("max(3,9)", 9),
            ("min(3,9)", 3),
            ("1<<4", 16),
            ("255&15", 15),
            ("5|2", 7),
            ("6^3", 5),
        ] {
            assert_eq!(eval_str(expr), Some(TclValue::Int(want)), "expr {{{expr}}}");
        }
    }

    #[test]
    fn const_fold_floats_and_logicals_match_tclsh() {
        // tclsh-verified floats: 1.5+2.5=4.0, 10.0/4=2.5, 3.0*2=6.0.
        assert_eq!(eval_str("1.5+2.5"), Some(TclValue::Float(4.0)));
        assert_eq!(eval_str("10.0/4"), Some(TclValue::Float(2.5)));
        assert_eq!(eval_str("3.0*2"), Some(TclValue::Float(6.0)));
        // tclsh-verified comparisons / logicals → 0/1 integers:
        //   2.5>1.5=1, "abc" eq "abc"=1, "abc" eq "abd"=0, "a" ne "b"=1,
        //   1&&0=0, 1||0=1, !0=1.
        for (expr, want) in [
            ("2.5>1.5", 1),
            (r#""abc" eq "abc""#, 1),
            (r#""abc" eq "abd""#, 0),
            (r#""a" ne "b""#, 1),
            ("1 && 0", 0),
            ("1 || 0", 1),
            ("!0", 1),
        ] {
            assert_eq!(eval_str(expr), Some(TclValue::Int(want)), "expr {{{expr}}}");
        }
    }

    #[test]
    fn const_fold_integer_division_floors_toward_negative_infinity() {
        // tclsh: integer `/` and `%` floor toward -inf (not truncate):
        //   -7/2 = -4 (not -3); -7%2 = 1; 7/-2 = -4; 7%-2 = -1.
        assert_eq!(eval_str("-7/2"), Some(TclValue::Int(-4)));
        assert_eq!(eval_str("-7%2"), Some(TclValue::Int(1)));
        assert_eq!(eval_str("7/-2"), Some(TclValue::Int(-4)));
        assert_eq!(eval_str("7%-2"), Some(TclValue::Int(-1)));
    }

    #[test]
    fn polymorphic_equality_uses_strict_numbers() {
        // `==` / `!=` compare numerically only when *both* operands are valid
        // Tcl numbers; otherwise as strings. Boolean words are NOT numbers for
        // comparison (tclsh: `expr {"true" == "1"}` → 0), so the comparison
        // must fall back to a string compare rather than coercing `true`→1.
        assert_eq!(eval_str(r#""true" == "1""#), Some(TclValue::Int(0)));
        assert_eq!(eval_str(r#""yes" == "1""#), Some(TclValue::Int(0)));
        assert_eq!(eval_str(r#""true" != "1""#), Some(TclValue::Int(1)));
        // Genuine numbers still compare numerically (incl. mixed int/float and
        // hex), and non-numeric strings string-compare.
        assert_eq!(eval_str(r#""5" == "5.0""#), Some(TclValue::Int(1)));
        assert_eq!(eval_str(r#""0x10" == "16""#), Some(TclValue::Int(1)));
        assert_eq!(eval_str(r#""foo" == "foo""#), Some(TclValue::Int(1)));
        assert_eq!(eval_str(r#""foo" == "bar""#), Some(TclValue::Int(0)));
    }

    #[test]
    fn dialect_ambiguous_operand_declines_to_fold() {
        // A leading-zero decimal is octal in tcl8.x but decimal in tcl9.0, so
        // its numeric-vs-string comparison is dialect-dependent — the
        // const-folder declines rather than risk a wrong answer (false I230).
        assert_eq!(eval_str(r#""08" == "8""#), None);
        assert_eq!(eval_str(r#""010" == "8""#), None);
        assert_eq!(eval_str(r#""8" != "08""#), None);
        // But unambiguous numbers and non-numbers still fold.
        assert_eq!(eval_str(r#""0" == "0""#), Some(TclValue::Int(1)));
        assert_eq!(eval_str(r#""0x10" == "16""#), Some(TclValue::Int(1)));
        assert_eq!(eval_str(r#""08" == "foo""#), None); // 08 still ambiguous
    }

    #[test]
    fn dialect_aware_leading_zero_folds_per_dialect() {
        let eval_d = |expr: &str, dialect: &str| {
            eval_tcl_expr_in_dialect(
                &parse_expr(expr, None),
                &Env::new(),
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
            )
        };
        // tcl8.x octal: `08`/`09` are *invalid* octal → treated as strings, so
        // `"08" == "8"` is a string compare → 0. `010` is valid octal (8), so
        // `"010" == "8"` compares numerically → 1.
        for d in ["tcl8.4", "tcl8.5", "tcl8.6", "f5-irules", "f5-iapps"] {
            assert_eq!(eval_d(r#""08" == "8""#, d), Some(TclValue::Int(0)), "{d}");
            assert_eq!(eval_d(r#""010" == "8""#, d), Some(TclValue::Int(1)), "{d}");
            assert_eq!(eval_d(r#""08" != "8""#, d), Some(TclValue::Int(1)), "{d}");
        }
        // tcl9.0 decimal (TIP 472): `08` → 8, `010` → 10, both numeric compares.
        assert_eq!(eval_d(r#""08" == "8""#, "tcl9.0"), Some(TclValue::Int(1)));
        assert_eq!(eval_d(r#""010" == "8""#, "tcl9.0"), Some(TclValue::Int(0)));
        assert_eq!(eval_d(r#""010" == "10""#, "tcl9.0"), Some(TclValue::Int(1)));
    }

    #[test]
    fn dialect_aware_leading_zero_folds_in_arithmetic() {
        // TP: the octal-vs-decimal split must also apply to arithmetic /
        // unary / math-function operands, not just comparisons. Each value
        // verified against real tclsh8.6: `010 + 1` = 9 (octal 8+1),
        // `010 * 2` = 16, `-010` = -8, `abs(-010)` = 8.
        let eval_d = |expr: &str, dialect: &str| {
            eval_tcl_expr_in_dialect(
                &parse_expr(expr, None),
                &Env::new(),
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
            )
        };
        for d in ["tcl8.4", "tcl8.5", "tcl8.6", "f5-irules", "f5-iapps"] {
            assert_eq!(eval_d("010 + 1", d), Some(TclValue::Int(9)), "{d}");
            assert_eq!(eval_d("010 * 2", d), Some(TclValue::Int(16)), "{d}");
            assert_eq!(eval_d("-010", d), Some(TclValue::Int(-8)), "{d}");
            assert_eq!(eval_d("abs(-010)", d), Some(TclValue::Int(8)), "{d}");
        }
        // tcl9.0 decimal (TIP 472): `010 + 1` = 11 (decimal 10+1).
        assert_eq!(eval_d("010 + 1", "tcl9.0"), Some(TclValue::Int(11)));
        assert_eq!(eval_d("-010", "tcl9.0"), Some(TclValue::Int(-10)));
    }

    #[test]
    fn dialect_blind_arithmetic_declines_on_bare_leading_zero() {
        // FN guard (regression for the fix): when the dialect is genuinely
        // unknown (plain `eval_tcl_expr`, no octal info at all), arithmetic
        // on a bare leading-zero literal whose octal and decimal readings
        // *disagree* must decline rather than silently pick one — `010` is
        // octal 8 vs decimal 10.
        assert_eq!(eval_str("010 + 1"), None);
        assert_eq!(eval_str("-010"), None);
        assert_eq!(eval_str("abs(-010)"), None);
        // Unaffected: no leading-zero operand, arithmetic still folds.
        assert_eq!(eval_str("10 + 1"), Some(TclValue::Int(11)));
        // Unaffected: `07` is 7 under both readings (7 is a valid octal
        // digit), so a dialect-blind fold is still sound here.
        assert_eq!(eval_str("07 + 1"), Some(TclValue::Int(8)));
    }

    #[test]
    fn invalid_octal_arithmetic_declines_under_octal_dialect() {
        // TN: `08 + 1` is a genuine Tcl *error* under the 8.x octal rule
        // (`08` is not valid octal — tclsh: "invalid bareword \"08\"") —
        // the const-folder has no error channel, so it must decline (defer
        // to the runtime, which will raise the real error) rather than
        // guess a decimal reading.
        let eval_d = |expr: &str, dialect: &str| {
            eval_tcl_expr_in_dialect(
                &parse_expr(expr, None),
                &Env::new(),
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
            )
        };
        assert_eq!(eval_d("08 + 1", "tcl8.6"), None);
        // Decimal dialect reads `08` as 8, so this is fine there.
        assert_eq!(eval_d("08 + 1", "tcl9.0"), Some(TclValue::Int(9)));
    }

    #[test]
    fn bpf_folds_leading_zero_as_decimal_like_its_tcl_9_runtime() {
        let eval_d = |expr: &str, dialect: &str| {
            eval_tcl_expr_in_dialect(
                &parse_expr(expr, None),
                &Env::new(),
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
            )
        };
        // bpf embeds Tcl 9.0 (dialect-profile-model.md D7): `010` is decimal
        // 10 — tclsh9.0-verified (`expr {010 + 1}` → 11, `expr {08 + 1}` →
        // 9). The old string-prefix heuristic (!starts_with("tcl9")) wrongly
        // read bpf as octal.
        assert_eq!(eval_d("010 + 1", "bpf"), Some(TclValue::Int(11)));
        assert_eq!(eval_d("08 + 1", "bpf"), Some(TclValue::Int(9)));
        // 8.x runtimes keep the octal rule: tclsh8.6-verified
        // (`expr {010 + 1}` → 9).
        assert_eq!(eval_d("010 + 1", "tcl8.6"), Some(TclValue::Int(9)));
        assert_eq!(eval_d("010 + 1", "f5-irules"), Some(TclValue::Int(9)));
    }

    #[test]
    fn no_runtime_profiles_abstain_from_octal_sensitive_folds() {
        let eval_d = |expr: &str, dialect: &str| {
            eval_tcl_expr_in_dialect(
                &parse_expr(expr, None),
                &Env::new(),
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
            )
        };
        // f5-bigip has no Tcl runtime and an unknown dialect resolves to the
        // permissive fallback: leading-zero-sensitive folds abstain (§11.1)
        // rather than guessing a base, while octal-insensitive arithmetic
        // still folds.
        for d in ["f5-bigip", "no-such-dialect"] {
            assert_eq!(eval_d("010 + 1", d), None, "{d}: abstain on 010");
            assert_eq!(eval_d("1 + 1", d), Some(TclValue::Int(2)), "{d}");
        }
    }

    #[test]
    fn leading_zero_octal_policy_follows_the_runtime_base() {
        // 8.x runtimes (plain and vendor) read leading zeros as octal.
        for d in [
            "tcl8.4",
            "tcl8.5",
            "tcl8.6",
            "f5-irules",
            "f5-iapps",
            "f5-tmsh",
            "expect",
        ] {
            assert_eq!(
                leading_zero_is_octal(
                    tcl_registry::model::ingress::resolve_environment(d).analyser_profile()
                ),
                Some(true),
                "{d}"
            );
        }
        // 9.x runtimes dropped the rule (TIP 114/472). bpf embeds Tcl 9.0,
        // so `010` is not octal there either.
        for d in ["tcl9.0", "tcl9.1", "bpf"] {
            assert_eq!(
                leading_zero_is_octal(
                    tcl_registry::model::ingress::resolve_environment(d).analyser_profile()
                ),
                Some(false),
                "{d}"
            );
        }
        // No Tcl runtime / unknown dialect: abstain, never guess (§11.1).
        assert_eq!(
            leading_zero_is_octal(
                tcl_registry::model::ingress::resolve_environment("f5-bigip").analyser_profile()
            ),
            None
        );
        assert_eq!(
            leading_zero_is_octal(
                tcl_registry::model::ingress::resolve_environment("no-such-dialect")
                    .analyser_profile()
            ),
            None
        );
    }

    #[test]
    fn literal_bool() {
        assert_eq!(parse_literal("true"), Some(TclValue::Int(1)));
        assert_eq!(parse_literal("yes"), Some(TclValue::Int(1)));
        assert_eq!(parse_literal("false"), Some(TclValue::Int(0)));
        assert_eq!(parse_literal("off"), Some(TclValue::Int(0)));
    }

    #[test]
    fn literal_bool_unique_prefix() {
        // `Tcl_GetBoolean` accepts unique prefixes in a boolean-coercion
        // context (verified against tclsh: `expr {1 && tr}` => 1,
        // `expr {ye && of}` => 0).
        for w in ["t", "tr", "tru", "y", "ye", "on"] {
            assert_eq!(parse_literal(w), Some(TclValue::Int(1)), "{w}");
        }
        for w in ["f", "fa", "n", "no", "of", "off"] {
            assert_eq!(parse_literal(w), Some(TclValue::Int(0)), "{w}");
        }
        // Ambiguous `o` (on/off) is not a boolean.
        assert_eq!(parse_literal("o"), None);
    }

    #[test]
    fn arithmetic_int() {
        assert_eq!(eval_str("1 + 2"), Some(TclValue::Int(3)));
        assert_eq!(eval_str("5 - 3"), Some(TclValue::Int(2)));
        assert_eq!(eval_str("4 * 5"), Some(TclValue::Int(20)));
        assert_eq!(eval_str("10 / 3"), Some(TclValue::Int(3)));
        assert_eq!(eval_str("10 % 3"), Some(TclValue::Int(1)));
    }

    #[test]
    fn arithmetic_int_floor_division_negative() {
        // Tcl: floor toward -inf.
        assert_eq!(eval_str("-7 / 2"), Some(TclValue::Int(-4)));
        assert_eq!(eval_str("7 / -2"), Some(TclValue::Int(-4)));
        // Modulo sign follows divisor.
        assert_eq!(eval_str("-7 % 2"), Some(TclValue::Int(1)));
        assert_eq!(eval_str("7 % -2"), Some(TclValue::Int(-1)));
    }

    #[test]
    fn arithmetic_float_promotion() {
        assert_eq!(eval_str("1 + 2.5"), Some(TclValue::Float(3.5)));
        assert_eq!(eval_str("10.0 / 4"), Some(TclValue::Float(2.5)));
    }

    #[test]
    fn division_by_zero() {
        assert_eq!(eval_str("1 / 0"), None);
        assert_eq!(eval_str("1 % 0"), None);
        // tclsh: `expr {0.0/0.0}` is a domain error (NaN) — declines.
        assert_eq!(eval_str("0.0 / 0.0"), None);
    }

    #[test]
    fn float_division_by_zero_with_nonzero_numerator_folds_to_infinity() {
        // TP (fixes a previous over-conservative decline): tclsh:
        // `expr {1.0/0.0}` -> Inf, `expr {-1.0/0.0}` -> -Inf,
        // `expr {1.0/-0.0}` -> -Inf. A non-zero numerator over a zero
        // divisor is a real, foldable IEEE value, not a domain error —
        // only 0.0/0.0 itself errors.
        assert_eq!(eval_str("1.0 / 0.0"), Some(TclValue::Float(f64::INFINITY)));
        assert_eq!(
            eval_str("-1.0 / 0.0"),
            Some(TclValue::Float(f64::NEG_INFINITY))
        );
        assert_eq!(
            eval_str("1.0 / -0.0"),
            Some(TclValue::Float(f64::NEG_INFINITY))
        );
    }

    #[test]
    fn pow_one_keeps_the_spelling_of_its_base() {
        for source in ["0x10 ** 1", "0b11 ** 0x1", "0xffffffffffffffffff ** 1"] {
            assert_eq!(eval_str(source), None, "{source}");
        }
        assert_eq!(eval_str("16 ** 1"), Some(TclValue::Int(16)));
        assert_eq!(eval_str("(0x10 + 0) ** 1"), Some(TclValue::Int(16)));
        assert_eq!(eval_str("0x10 ** 2"), Some(TclValue::Int(256)));
        assert_eq!(eval_str("1.50 ** 1"), Some(TclValue::Float(1.5)));
    }

    #[test]
    fn pow_integer() {
        assert_eq!(eval_str("2 ** 10"), Some(TclValue::Int(1024)));
        // An integer to the first power keeps its spelling, which a folded
        // number has not (tclsh 8.5 to 9.1: `0x10`, `010`).
        assert_eq!(eval_str("0x10 ** 1"), None);
        assert_eq!(eval_str("(0x10 + 0) ** 1"), Some(TclValue::Int(16)));
        assert_eq!(eval_str("2 ** 0"), Some(TclValue::Int(1)));
        assert_eq!(eval_str("0 ** 5"), Some(TclValue::Int(0)));
        assert_eq!(eval_str("(-1) ** 3"), Some(TclValue::Int(-1)));
        assert_eq!(eval_str("(-1) ** 4"), Some(TclValue::Int(1)));
        // |base| > 1 with negative exp → 0 (Tcl integer rules).
        assert_eq!(eval_str("2 ** -5"), Some(TclValue::Int(0)));
        // 0 ** negative → error.
        assert_eq!(eval_str("0 ** -1"), None);
    }

    #[test]
    fn comparisons_return_0_or_1() {
        assert_eq!(eval_str("1 < 2"), Some(TclValue::Int(1)));
        assert_eq!(eval_str("2 < 1"), Some(TclValue::Int(0)));
        assert_eq!(eval_str("3 == 3"), Some(TclValue::Int(1)));
        assert_eq!(eval_str("3 != 3"), Some(TclValue::Int(0)));
    }

    #[test]
    fn mixed_int_double_comparisons_are_exact_past_2_pow_53() {
        // tclsh (8.6 and 9.0): a wide compares against a double at full
        // precision, not through a lossy both-as-f64 conversion.
        //   expr {9007199254740993 == 9007199254740992.0} → 0
        //   expr {9007199254740993 >  9007199254740992.0} → 1
        //   expr {9007199254740993 >  9007199254740993.0} → 1  (the float
        //   literal itself rounds down to …992.0)
        assert_eq!(
            eval_str("9007199254740993 == 9007199254740992.0"),
            Some(TclValue::Int(0))
        );
        assert_eq!(
            eval_str("9007199254740993 > 9007199254740992.0"),
            Some(TclValue::Int(1))
        );
        assert_eq!(
            eval_str("9007199254740993 > 9007199254740993.0"),
            Some(TclValue::Int(1))
        );
        assert_eq!(
            eval_str("20000000000000003 < 20000000000000004.0"),
            Some(TclValue::Int(1))
        );
        // Order flipped: the double on the left.
        assert_eq!(
            eval_str("9007199254740992.0 < 9007199254740993"),
            Some(TclValue::Int(1))
        );
    }

    #[test]
    fn nan_comparisons_follow_tcl_unordered_rule() {
        // tclsh: `set x NaN; expr {$x == 1}` → 0, `!=` → 1, every ordering
        // comparison → 0 — numeric-unordered, NOT a string comparison.
        let mut env = Env::new();
        env.insert("x".to_owned(), EnvValue::Str("NaN".to_owned()));
        assert_eq!(eval_str_env("$x == 1", &env), Some(TclValue::Int(0)));
        assert_eq!(eval_str_env("$x != 1", &env), Some(TclValue::Int(1)));
        assert_eq!(eval_str_env("$x < 1", &env), Some(TclValue::Int(0)));
        assert_eq!(eval_str_env("$x <= 1", &env), Some(TclValue::Int(0)));
        assert_eq!(eval_str_env("$x > 1", &env), Some(TclValue::Int(0)));
        assert_eq!(eval_str_env("$x >= 1", &env), Some(TclValue::Int(0)));
        // NaN != NaN numerically… but `eq` is a string comparison, so the
        // spelling matters there instead (both verified against tclsh).
        assert_eq!(eval_str_env("$x == $x", &env), Some(TclValue::Int(0)));
        assert_eq!(eval_str_env("$x eq $x", &env), Some(TclValue::Int(1)));
    }

    #[test]
    fn wide_vs_2_pow_63_double_declines_to_fold() {
        // `9223372036854775807 < 9223372036854775808.0` is answered
        // platform-dependently by C Tcl (UB in its double→wide cast: x86-64
        // says 0, a saturating conversion says 1, exact maths says 1) — the
        // folder must decline rather than bake in any one answer.
        assert_eq!(
            eval_str("9223372036854775807 < 9223372036854775808.0"),
            None
        );
        assert_eq!(
            eval_str("9223372036854775807 == 9223372036854775808.0"),
            None
        );
        // The negative mirror is well-defined (−2⁶³ is representable): fold.
        assert_eq!(
            eval_str("-9223372036854775807-1 == -9223372036854775808.0"),
            Some(TclValue::Int(1))
        );
        // And a double clearly past the boundary is well-defined: 2⁶³−1 < 9.3e18.
        assert_eq!(
            eval_str("9223372036854775807 < 9.3e18"),
            Some(TclValue::Int(1))
        );
    }

    #[test]
    fn string_comparisons() {
        assert_eq!(eval_str("1 eq 1"), Some(TclValue::Int(1)));
        assert_eq!(eval_str("1 ne 2"), Some(TclValue::Int(1)));
    }

    #[test]
    fn string_comparisons_fold_string_operands() {
        // `eq`/`ne`/`lt`/`gt`/`le`/`ge` compare
        // operands AS strings, so string-only operands fold
        // (an earlier numeric parse returned None for them).
        assert_eq!(eval_str("\"x\" eq \"y\""), Some(TclValue::Int(0)));
        assert_eq!(eval_str("\"x\" ne \"y\""), Some(TclValue::Int(1)));
        assert_eq!(eval_str("\"x\" eq \"x\""), Some(TclValue::Int(1)));
        // Lexical ordering on string operands.
        assert_eq!(eval_str("\"abc\" lt \"abd\""), Some(TclValue::Int(1)));
        assert_eq!(eval_str("\"b\" gt \"a\""), Some(TclValue::Int(1)));
        // `5 eq 5.0` compares the strings "5" vs "5.0" (→ 0), matching
        // C Tcl 9 — a regression guard for the numeric-looking case.
        assert_eq!(eval_str("5 eq 5.0"), Some(TclValue::Int(0)));
    }

    #[test]
    fn short_circuit_and() {
        // Second operand is an unbound variable — short-circuit must
        // avoid evaluating it when the first operand is falsy.
        let env = Env::new();
        assert_eq!(eval_str_env("0 && $undef", &env), Some(TclValue::Int(0)));
    }

    #[test]
    fn short_circuit_or() {
        let env = Env::new();
        assert_eq!(eval_str_env("1 || $undef", &env), Some(TclValue::Int(1)));
    }

    #[test]
    fn constant_condition_uses_the_operands_reached_by_nested_guards() {
        for (source, expected) in [
            ("(0 && [opaque]) && [opaque]", Some(false)),
            ("(1 || [opaque]) || [opaque]", Some(true)),
            ("!(1 ? 1 : [opaque]) && [opaque]", Some(false)),
            ("(1 && [opaque]) && 0", None),
            ("0 ? 1 : abs(-1)", None),
        ] {
            assert_eq!(
                constant_condition(&parse_expr(source, None), FoldPolicy::default()),
                expected,
                "{source}"
            );
        }
    }

    #[test]
    fn literal_division_proves_only_the_integer_zero_error() {
        for (source, raises) in [
            ("1 / 0", true),
            ("1 % -0", true),
            ("1 / 0.0", false),
            ("1 / 2", false),
            ("1 / $divisor", false),
            ("1 / abs(0)", false),
        ] {
            assert_eq!(
                literal_arithmetic_raises(&parse_expr(source, None), FoldPolicy::default()),
                raises,
                "{source}"
            );
        }
    }

    #[test]
    fn ternary_selects_correct_branch() {
        assert_eq!(eval_str("1 ? 10 : 20"), Some(TclValue::Int(10)));
        assert_eq!(eval_str("0 ? 10 : 20"), Some(TclValue::Int(20)));
    }

    #[test]
    fn unary_operators() {
        assert_eq!(eval_str("-5"), Some(TclValue::Int(-5)));
        assert_eq!(eval_str("+5"), Some(TclValue::Int(5)));
        assert_eq!(eval_str("!0"), Some(TclValue::Int(1)));
        assert_eq!(eval_str("!1"), Some(TclValue::Int(0)));
        assert_eq!(eval_str("~0"), Some(TclValue::Int(-1)));
    }

    #[test]
    fn bitwise_operators() {
        assert_eq!(eval_str("0xff & 0x0f"), Some(TclValue::Int(0x0f)));
        assert_eq!(eval_str("0xf0 | 0x0f"), Some(TclValue::Int(0xff)));
        assert_eq!(eval_str("0xff ^ 0x0f"), Some(TclValue::Int(0xf0)));
    }

    #[test]
    fn shifts() {
        assert_eq!(eval_str("1 << 4"), Some(TclValue::Int(16)));
        assert_eq!(eval_str("16 >> 2"), Some(TclValue::Int(4)));
        // Negative shift count is undefined.
        assert_eq!(eval_str("1 << -1"), None);
    }

    #[test]
    fn right_shift_at_and_past_width() {
        // `x >> 64` must not execute a 64-bit shift (which
        // panics in debug / masks to `x >> 0` in release). At >= 64 the
        // result is the replicated sign bit.
        assert_eq!(eval_str("5 >> 64"), Some(TclValue::Int(0)));
        assert_eq!(eval_str("5 >> 65"), Some(TclValue::Int(0)));
        assert_eq!(eval_str("-5 >> 64"), Some(TclValue::Int(-1)));
        assert_eq!(eval_str("-5 >> 100"), Some(TclValue::Int(-1)));
        // Just below the boundary still shifts normally.
        assert_eq!(eval_str("-1 >> 63"), Some(TclValue::Int(-1)));
    }

    #[test]
    fn variable_resolution_from_env() {
        let mut env = Env::new();
        env.insert("x".into(), EnvValue::Int(42));
        assert_eq!(eval_str_env("$x + 8", &env), Some(TclValue::Int(50)));
    }

    #[test]
    fn unbound_variable_is_none() {
        let env = Env::new();
        assert_eq!(eval_str_env("$undef + 1", &env), None);
    }

    /// A command substitution an expression evaluates is the nested
    /// service's to run, not the evaluator's: on its own the evaluator has no
    /// service to ask and answers neither program. With the service at
    /// `LocalWrites` and `x` holding 1, `[incr x] + 1` is 3 and the state
    /// holds the write that makes `x` 2; under `EffectFreeOnly` the write is
    /// `StatefulNested`. A command that reads the wall clock has no answer
    /// under any policy, and makes no write.
    #[test]
    fn command_substitution_evaluates_through_the_nested_service() {
        use crate::value_transfer::evaluate_over_x;
        use tcl_registry::value_transfer::{
            DeclineReason, ExactValueOrUnavailable, LiftedAnswer, NestedPolicy, StoreOutcome,
        };
        assert_eq!(eval_str("[incr x] + 1"), None);
        assert_eq!(eval_str("[clock seconds] + 1"), None);

        let LiftedAnswer::Evaluated(outcomes) =
            evaluate_over_x("[incr x] + 1", NestedPolicy::LocalWrites)
        else {
            panic!("the nested service evaluates `[incr x] + 1` under `LocalWrites`");
        };
        let [outcome] = outcomes.as_slice() else {
            panic!("one outcome: {outcomes:?}");
        };
        let ExactValueOrUnavailable::Exact(result) = &outcome.result else {
            panic!("an exact result: {outcome:?}");
        };
        assert_eq!(result.bytes, b"3");
        let [(place, StoreOutcome::Write { value, .. })] = outcome.nested_writes.as_slice() else {
            panic!("one write: {:?}", outcome.nested_writes);
        };
        assert_eq!(
            (place.name.as_str(), value.bytes.as_slice()),
            ("x", &b"2"[..])
        );

        assert!(matches!(
            evaluate_over_x("[incr x] + 1", NestedPolicy::EffectFreeOnly),
            LiftedAnswer::Declined(DeclineReason::StatefulNested)
        ));
        for nested in [NestedPolicy::EffectFreeOnly, NestedPolicy::LocalWrites] {
            assert!(
                matches!(
                    evaluate_over_x("[clock seconds] + 1", nested),
                    LiftedAnswer::Declined(_)
                ),
                "{nested:?}"
            );
        }
    }

    #[test]
    fn format_tcl_value_int_and_float() {
        assert_eq!(format_tcl_value(&TclValue::Int(42)), "42");
        assert_eq!(format_tcl_value(&TclValue::Int(-7)), "-7");
        assert_eq!(format_tcl_value(&TclValue::Float(1.5)), "1.5");
        // Integer-valued floats render with trailing .0.
        assert_eq!(format_tcl_value(&TclValue::Float(3.0)), "3.0");
    }

    #[test]
    fn overflow_promotes_to_exact_bignum() {
        // 10 ** 100 overflows a wide: C Tcl promotes to a bignum and so does
        // the folder (`type-tracking.md`) — exactly, never wrapped.
        let want = format!("1{}", "0".repeat(100));
        assert_eq!(
            eval_str("10 ** 100").map(|v| format_tcl_value(&v)),
            Some(want)
        );
    }

    // matches_regex is never constant-folded.

    #[test]
    fn irules_matches_regex_is_not_folded() {
        // `matches_regex` is deferred to the runtime ARE engine rather
        // than folded via the Rust `regex` crate (whose syntax/semantics
        // differ from Tcl ARE), so the constant evaluator returns None
        // for every pattern — even ones the Rust engine could match.
        for expr in [
            r#""hello world" matches_regex "world""#,
            r#""hello" matches_regex "^bye""#,
            r#""abc123" matches_regex "^[a-z]+[0-9]+$""#,
            r#""apple" matches_regex "apple|orange""#,
            r#""prefix-world-suffix" matches_regex "world""#,
            r#""abc" matches_regex "(?=a)abc""#,
            r#""abc" matches_regex "[unterminated""#,
        ] {
            assert_eq!(eval_irules(expr), None, "{expr}");
        }
    }

    // Simple iRules string ops.

    /// `FoldOps::binary_other` must only fold the iRules word operators under
    /// an iRules dialect, and decline (not panic, not silently misfold)
    /// everywhere else — the defence-in-depth check for
    /// call sites that reach this evaluator without a dialect string
    /// (`eval_tcl_expr`/`eval_tcl_expr_with_octal`).
    #[test]
    fn irules_contains_folds_under_irules_and_declines_under_plain_tcl() {
        let node_irules = parse_expr(r#""abc" contains "b""#, Some("f5-irules"));
        let env = Env::new();

        // Folds to true under the iRules dialect.
        assert_eq!(
            eval_tcl_expr_in_dialect(&node_irules, &env, tcl_dialect::DialectProfile::irules()),
            Some(TclValue::Int(1))
        );

        // The bare, dialect-less entry points decline rather than assume
        // plain Tcl — no fold, no crash.
        assert_eq!(eval_tcl_expr(&node_irules, &env), None);
        assert_eq!(eval_tcl_expr_with_octal(&node_irules, &env, None), None);

        // And explicitly asking for a plain-Tcl dialect also declines.
        assert_eq!(
            eval_tcl_expr_in_dialect(
                &node_irules,
                &env,
                tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile()
            ),
            None
        );
    }

    #[test]
    fn irules_contains() {
        assert_eq!(
            eval_irules(r#""hello world" contains "world""#),
            Some(TclValue::Int(1))
        );
        assert_eq!(
            eval_irules(r#""hello" contains "bye""#),
            Some(TclValue::Int(0))
        );
    }

    #[test]
    fn irules_starts_with() {
        assert_eq!(
            eval_irules(r#""foobar" starts_with "foo""#),
            Some(TclValue::Int(1))
        );
        assert_eq!(
            eval_irules(r#""foobar" starts_with "bar""#),
            Some(TclValue::Int(0))
        );
    }

    #[test]
    fn irules_ends_with() {
        assert_eq!(
            eval_irules(r#""foobar" ends_with "bar""#),
            Some(TclValue::Int(1))
        );
        assert_eq!(
            eval_irules(r#""foobar" ends_with "foo""#),
            Some(TclValue::Int(0))
        );
    }

    #[test]
    fn irules_str_equals() {
        assert_eq!(eval_irules(r#""abc" equals "abc""#), Some(TclValue::Int(1)));
        assert_eq!(eval_irules(r#""abc" equals "xyz""#), Some(TclValue::Int(0)));
    }

    #[test]
    fn irules_string_op_with_bound_variable() {
        let mut env = Env::new();
        env.insert("name".into(), EnvValue::Str("production".into()));
        assert_eq!(
            eval_irules_env(r#"$name contains "prod""#, &env),
            Some(TclValue::Int(1))
        );
    }

    // matches_glob + in/ni.

    #[test]
    fn irules_matches_glob_star() {
        assert_eq!(
            eval_irules(r#""hello world" matches_glob "hello*""#),
            Some(TclValue::Int(1))
        );
        assert_eq!(
            eval_irules(r#""hello world" matches_glob "*world""#),
            Some(TclValue::Int(1))
        );
        assert_eq!(
            eval_irules(r#""hello world" matches_glob "*lo w*""#),
            Some(TclValue::Int(1))
        );
    }

    /// A bracket class is written braced: a quoted operand is substituted,
    /// so `"a[bxy]c"` would run the command `bxy` (tclsh 8.4 to 9.1 raise
    /// `invalid command name "bxy"` for `expr {"abc" eq "a[bxy]c"}`) and
    /// declines here.
    #[test]
    fn irules_matches_glob_question_and_class() {
        assert_eq!(
            eval_irules(r#""abc" matches_glob "a?c""#),
            Some(TclValue::Int(1))
        );
        // A class is written braced: inside `"…"` the `[bxy]` is a command
        // substitution, which the folder declines (#2227).
        assert_eq!(
            eval_irules(r#""abc" matches_glob {a[bxy]c}"#),
            Some(TclValue::Int(1))
        );
        assert_eq!(
            eval_irules(r#""axc" matches_glob {a[bxy]c}"#),
            Some(TclValue::Int(1))
        );
        assert_eq!(
            eval_irules(r#""azc" matches_glob {a[bxy]c}"#),
            Some(TclValue::Int(0))
        );
        assert_eq!(eval_irules(r#""abc" matches_glob "a[bxy]c""#), None);
    }

    #[test]
    fn irules_matches_glob_rejects_on_mismatch() {
        assert_eq!(
            eval_irules(r#""hello" matches_glob "world""#),
            Some(TclValue::Int(0))
        );
    }

    /// The F5 core is 8.4.6, which has no `in`/`ni` (measured; W003), so
    /// the iRules fold of a membership test declines.
    #[test]
    fn irules_in_and_ni_fold_nothing() {
        assert_eq!(eval_irules(r#""b" in "a b c""#), None);
        assert_eq!(eval_irules(r#""d" ni "a b c""#), None);
    }

    #[test]
    fn split_tcl_list_handles_braces_and_quotes() {
        assert_eq!(
            split_tcl_list("a b c", tcl_syntax::word_rules::WordValueRules::default()),
            vec!["a", "b", "c"]
        );
        assert_eq!(
            split_tcl_list(
                "{hello world} foo",
                tcl_syntax::word_rules::WordValueRules::default()
            ),
            vec!["hello world", "foo"]
        );
        assert_eq!(
            split_tcl_list("", tcl_syntax::word_rules::WordValueRules::default()),
            Vec::<String>::new()
        );
    }

    #[test]
    fn matches_glob_folds_through_shared_string_match() {
        // `matches_glob` (iRules dialect) now folds through the shared
        // `tcl_syntax::glob` (one `string match` dialect); see that module for
        // the full grammar.
        assert_eq!(
            eval_irules(r#""abc" matches_glob "a*c""#),
            Some(TclValue::Int(1))
        );
        assert_eq!(
            eval_irules(r#""ab" matches_glob "a*c""#),
            Some(TclValue::Int(0))
        );
        assert_eq!(
            eval_irules(r#""abc" matches_glob "a?c""#),
            Some(TclValue::Int(1))
        );
        assert_eq!(
            eval_irules(r#""abc" matches_glob "a?d""#),
            Some(TclValue::Int(0))
        );
    }

    // (string-delimiter stripping now lives in the shared `tcl_syntax::expr`
    // walk — `strip_delims` — and is exercised by its tests.)

    // Math function dispatch.

    #[test]
    fn math_abs_int_and_float() {
        assert_eq!(eval_str("abs(-5)"), Some(TclValue::Int(5)));
        assert_eq!(eval_str("abs(-1.5)"), Some(TclValue::Float(1.5)));
    }

    #[test]
    fn lshift_overflowing_a_wide_promotes_exactly() {
        // Promotes: `1 << 63` overflows a wide; Tcl promotes to
        // the bignum 9223372036854775808 and the folder now computes it
        // exactly (never the wrapped `i64::MIN`).
        assert_eq!(
            eval_str("1 << 63").map(|v| format_tcl_value(&v)),
            Some("9223372036854775808".to_owned())
        );
        assert_eq!(
            eval_str("1 << 64").map(|v| format_tcl_value(&v)),
            Some("18446744073709551616".to_owned())
        );
        assert_eq!(
            eval_str("2 << 62").map(|v| format_tcl_value(&v)),
            Some("9223372036854775808".to_owned())
        );
        // (TN / FP-guard) In-range shifts still fold to the exact wide.
        assert_eq!(eval_str("1 << 62"), Some(TclValue::Int(1i64 << 62)));
        assert_eq!(eval_str("1 << 0"), Some(TclValue::Int(1)));
        assert_eq!(eval_str("3 << 4"), Some(TclValue::Int(48)));
        // `0 << y` never overflows, for any non-negative count.
        assert_eq!(eval_str("0 << 63"), Some(TclValue::Int(0)));
        assert_eq!(eval_str("0 << 100"), Some(TclValue::Int(0)));
        // A negative-magnitude shift that stays in range folds normally.
        assert_eq!(eval_str("-1 << 4"), Some(TclValue::Int(-16)));
        // A count past the smallness cap declines — a folded literal of
        // thousands of digits helps nobody.
        assert_eq!(eval_str("1 << 100000"), None);
    }

    /// NaN in a boolean context is a C Tcl domain error ("floating point
    /// value is Not a Number"), so the folder declines — it must never pick
    /// a truth value (tclsh-verified; `Inf` IS truthy).
    #[test]
    fn nan_in_boolean_context_declines() {
        assert_eq!(eval_str("NaN ? 1 : 0"), None);
        assert_eq!(eval_str("!NaN"), None);
        assert_eq!(eval_str("NaN && 1"), None);
        assert_eq!(eval_str("Inf ? 1 : 0"), Some(TclValue::Int(1)));
        assert_eq!(eval_str("!Inf"), Some(TclValue::Int(0)));
    }

    /// The float-edge reference table (tclsh 8.6.14; 9.0 agrees). Errors fold
    /// to `None`; values fold to C's exact canonical text:
    ///
    /// ```text
    /// NaN + 1      => error (non-numeric operand)      -NaN / +NaN => error
    /// NaN == NaN   => 0     NaN != 1.0 => 1   NaN < 1 => 0   (IEEE unordered,
    ///                                                          NOT an error)
    /// Inf - Inf    => error (domain)   Inf * 0 => error (domain)
    /// Inf + 1      => Inf   -Inf * -1 => Inf   Inf == Inf => 1
    /// 5.0 / 0      => Inf   -5.0 / 0 => -Inf   0.0/0.0 => error
    /// 1e309        => Inf   4.9e-324 => 5e-324 (denormal round-trip)
    /// -0.0         => -0.0  0.0 == -0.0 => 1   -0.0 + 0.0 => 0.0
    /// isqrt(4611686018427387903) => 2147483647 (exact, not the f64 2^31)
    /// ```
    #[test]
    fn float_edge_oracle_table() {
        let fold = |e: &str| eval_str(e).map(|v| format_tcl_value(&v));
        // NaN in arithmetic / unary: operand errors — decline.
        assert_eq!(eval_str("NaN + 1"), None);
        assert_eq!(eval_str("-NaN"), None);
        assert_eq!(eval_str("+NaN"), None);
        // NaN in comparisons: IEEE unordered values, NOT errors.
        assert_eq!(eval_str("NaN == NaN"), Some(TclValue::Int(0)));
        assert_eq!(eval_str("NaN != 1.0"), Some(TclValue::Int(1)));
        assert_eq!(eval_str("NaN < 1"), Some(TclValue::Int(0)));
        // NaN results are domain errors — decline.
        assert_eq!(eval_str("Inf - Inf"), None);
        assert_eq!(eval_str("Inf * 0"), None);
        // Inf propagates as a real value.
        assert_eq!(fold("Inf + 1"), Some("Inf".into()));
        assert_eq!(fold("-Inf * -1"), Some("Inf".into()));
        assert_eq!(eval_str("Inf == Inf"), Some(TclValue::Int(1)));
        assert_eq!(
            eval_str("Inf > 9223372036854775807"),
            Some(TclValue::Int(1))
        );
        // Float division by (any) zero: ±Inf; 0.0/0.0 is the domain error.
        assert_eq!(fold("5.0 / 0"), Some("Inf".into()));
        assert_eq!(fold("-5.0 / 0"), Some("-Inf".into()));
        assert_eq!(eval_str("0.0 / 0.0"), None);
        // Overflowing literals parse to Inf; denormals round-trip.
        assert_eq!(fold("1e309"), Some("Inf".into()));
        assert_eq!(fold("4.9e-324"), Some("5e-324".into()));
        assert_eq!(fold("1e-330"), Some("0.0".into()));
        // Signed zero.
        assert_eq!(fold("-0.0"), Some("-0.0".into()));
        assert_eq!(eval_str("0.0 == -0.0"), Some(TclValue::Int(1)));
        assert_eq!(fold("-0.0 + 0.0"), Some("0.0".into()));
        // Exact integer square root at the f64-rounding edge.
        assert_eq!(
            eval_str("isqrt(4611686018427387903)"),
            Some(TclValue::Int(2_147_483_647))
        );
        assert_eq!(
            eval_str("isqrt(9223372036854775806)"),
            Some(TclValue::Int(3_037_000_499))
        );
        // int()/round() beyond a wide: int() is dialect-divergent (8.6 wraps
        // mod 2^64, 9.0 is exact) — decline; int(Inf)/int(NaN) are errors.
        assert_eq!(eval_str("int(1e300)"), None);
        assert_eq!(eval_str("int(Inf)"), None);
        assert_eq!(eval_str("int(NaN)"), None);
    }

    /// Values verified on tclsh 8.6.14/9.0 (see type-tracking.md):
    /// exact integer arithmetic at and beyond the wide
    /// boundary, floor div/mod, double contamination, and bignum demotion.
    #[test]
    fn bignum_oracle_corpus() {
        let fold = |e: &str| eval_str(e).map(|v| format_tcl_value(&v));
        // Exact integer arithmetic at 2^53 (f64 would merge these).
        assert_eq!(
            fold("9007199254740992 + 1"),
            Some("9007199254740993".into())
        );
        // One double operand contaminates — with f64's genuine rounding.
        assert_eq!(
            fold("9007199254740992 + 1.0"),
            Some("9007199254740992.0".into())
        );
        // Wide → bignum promotion by result magnitude.
        assert_eq!(fold("2 ** 64"), Some("18446744073709551616".into()));
        assert_eq!(
            fold("9223372036854775807 + 1"),
            Some("9223372036854775808".into())
        );
        assert_eq!(
            fold("9223372036854775807 * 2"),
            Some("18446744073709551614".into())
        );
        // Bignum arithmetic is exact, and demotes back to a wide when the
        // result fits.
        assert_eq!(
            fold("18446744073709551616 + 1"),
            Some("18446744073709551617".into())
        );
        assert_eq!(
            eval_str("18446744073709551616 - 18446744073709551616"),
            Some(TclValue::Int(0))
        );
        // Floor division / modulus, both tiers.
        assert_eq!(eval_str("7 / 2"), Some(TclValue::Int(3)));
        assert_eq!(eval_str("-7 / 2"), Some(TclValue::Int(-4)));
        assert_eq!(eval_str("-7 % 2"), Some(TclValue::Int(1)));
        assert_eq!(
            fold("-18446744073709551616 / 3"),
            Some("-6148914691236517206".into())
        );
        assert_eq!(eval_str("18446744073709551617 % 2"), Some(TclValue::Int(1)));
        // Negation off the wide edge promotes; double negation demotes back.
        assert_eq!(
            fold("0 - (-9223372036854775807 - 1)"),
            Some("9223372036854775808".into())
        );
        // Bignum comparisons are exact (distinct beyond-2^53 values).
        assert_eq!(
            eval_str("18446744073709551617 > 18446744073709551616"),
            Some(TclValue::Int(1))
        );
        assert_eq!(
            eval_str("9007199254740993 == 9007199254740992"),
            Some(TclValue::Int(0))
        );
        // Bitwise on the bignum tier (two's-complement).
        assert_eq!(
            fold("18446744073709551616 | 1"),
            Some("18446744073709551617".into())
        );
        assert_eq!(
            fold("~18446744073709551616"),
            Some("-18446744073709551617".into())
        );
    }

    #[test]
    fn arith_rejects_boolean_words() {
        // Arithmetic/unary/mathfunc reject boolean words the
        // way Tcl's numeric context does — folding them would replace an error
        // with a value. All of these are Tcl errors, so the folder declines.
        assert_eq!(eval_str("true + 0"), None); // (TP)
        assert_eq!(eval_str("yes * 2"), None);
        assert_eq!(eval_str("off - 1"), None);
        assert_eq!(eval_str("-true"), None);
        assert_eq!(eval_str("~yes"), None);
        assert_eq!(eval_str("abs(true)"), None);
        assert_eq!(eval_str("int(no)"), None);
        // (TN / FP-guard) Genuine numbers still fold, and the boolean-accepting
        // constructs (`!`, `bool()`) keep working.
        assert_eq!(eval_str("1 + 0"), Some(TclValue::Int(1)));
        assert_eq!(eval_str("abs(-5)"), Some(TclValue::Int(5)));
        assert_eq!(eval_str("!true"), Some(TclValue::Int(0))); // logical not takes a bool
        assert_eq!(eval_str("!0"), Some(TclValue::Int(1)));
        assert_eq!(eval_str("bool(true)"), Some(TclValue::Int(1))); // bool() accepts words
        assert_eq!(eval_str("bool(no)"), Some(TclValue::Int(0)));
        assert_eq!(eval_str("bool(42)"), Some(TclValue::Int(1)));
    }

    #[test]
    fn math_int_conversion_truncates() {
        assert_eq!(eval_str("int(3.7)"), Some(TclValue::Int(3)));
        assert_eq!(eval_str("int(-3.7)"), Some(TclValue::Int(-3)));
        assert_eq!(eval_str("entier(2.9)"), Some(TclValue::Int(2)));
        assert_eq!(eval_str("wide(1)"), Some(TclValue::Int(1)));
    }

    #[test]
    fn math_double_promotes_ints() {
        assert_eq!(eval_str("double(3)"), Some(TclValue::Float(3.0)));
    }

    #[test]
    fn math_bool_normalises_to_01() {
        assert_eq!(eval_str("bool(42)"), Some(TclValue::Int(1)));
        assert_eq!(eval_str("bool(0)"), Some(TclValue::Int(0)));
        assert_eq!(eval_str("bool(0.0)"), Some(TclValue::Int(0)));
    }

    #[test]
    fn math_round_ties_away_from_zero() {
        // Tcl round: 0.5 → 1, -0.5 → -1 (NOT banker's rounding).
        assert_eq!(eval_str("round(0.5)"), Some(TclValue::Int(1)));
        assert_eq!(eval_str("round(-0.5)"), Some(TclValue::Int(-1)));
        assert_eq!(eval_str("round(1.5)"), Some(TclValue::Int(2)));
        assert_eq!(eval_str("round(-1.5)"), Some(TclValue::Int(-2)));
        assert_eq!(eval_str("round(2.5)"), Some(TclValue::Int(3)));
    }

    /// The fold is C's `modf` form, not `floor(d + 0.5)`, which rounds twice
    /// and would bake `1` and `4503599627370498` into the compiled code where
    /// tclsh 8.6.16/9.0.4 answer `0` and `4503599627370497`.
    #[test]
    fn math_round_folds_the_exact_value_not_d_plus_a_half() {
        assert_eq!(
            eval_str("round(0.49999999999999994)"),
            Some(TclValue::Int(0))
        );
        assert_eq!(
            eval_str("round(-0.49999999999999994)"),
            Some(TclValue::Int(0))
        );
        assert_eq!(
            eval_str("round(4503599627370497.0)"),
            Some(TclValue::Int(4_503_599_627_370_497))
        );
        assert_eq!(
            eval_str("round(-4503599627370497.0)"),
            Some(TclValue::Int(-4_503_599_627_370_497))
        );
        assert_eq!(
            eval_str("round(2251799813685248.5)"),
            Some(TclValue::Int(2_251_799_813_685_249))
        );
    }

    #[test]
    fn math_ceil_and_floor_return_floats() {
        assert_eq!(eval_str("ceil(1.2)"), Some(TclValue::Float(2.0)));
        assert_eq!(eval_str("floor(1.8)"), Some(TclValue::Float(1.0)));
    }

    #[test]
    fn math_min_max_preserve_int_width() {
        assert_eq!(eval_str("min(3, 1, 2)"), Some(TclValue::Int(1)));
        assert_eq!(eval_str("max(3, 1, 2)"), Some(TclValue::Int(3)));
        // A mixed int/float call returns the
        // *winning* argument's own value, preserving its type — it does not
        // widen to float just because a float appeared among the operands.
        // `min(1, 2.5)` is `1` (an Int, since 1 wins), not `1.0` (confirmed
        // tclsh8.6/9.0); `max(1, 2.5)` is `2.5` (a Float, since 2.5 wins).
        assert_eq!(eval_str("min(1, 2.5)"), Some(TclValue::Int(1)));
        assert_eq!(eval_str("max(1, 2.5)"), Some(TclValue::Float(2.5)));
    }

    #[test]
    fn math_sqrt_and_pow() {
        assert_eq!(eval_str("sqrt(16)"), Some(TclValue::Float(4.0)));
        assert_eq!(eval_str("pow(2, 10)"), Some(TclValue::Float(1024.0)));
    }

    #[test]
    fn math_sqrt_negative_is_domain_error() {
        assert_eq!(eval_str("sqrt(-1)"), None);
    }

    #[test]
    fn math_log_zero_and_negative_domain_error() {
        assert_eq!(eval_str("log(-1)"), None);
        // log(0) → -inf, treated as success (Tcl returns -inf too).
        let v = eval_str("log(0)");
        assert!(matches!(v, Some(TclValue::Float(f)) if f.is_infinite()));
    }

    #[test]
    fn math_atan2_and_hypot() {
        // atan2(0, 1) = 0, hypot(3, 4) = 5
        assert_eq!(eval_str("atan2(0, 1)"), Some(TclValue::Float(0.0)));
        assert_eq!(eval_str("hypot(3, 4)"), Some(TclValue::Float(5.0)));
    }

    #[test]
    fn math_trig_approx() {
        // sin(0) == 0.
        assert!(matches!(
            eval_str("sin(0)"),
            Some(TclValue::Float(f)) if f == 0.0
        ));
    }

    #[test]
    fn math_classification() {
        assert_eq!(eval_str("isinf(1)"), Some(TclValue::Int(0)));
        assert_eq!(eval_str("isnan(1.0)"), Some(TclValue::Int(0)));
        assert_eq!(eval_str("isfinite(1.0)"), Some(TclValue::Int(1)));
    }

    #[test]
    fn math_isqrt_accepts_float_truncating_first() {
        assert_eq!(eval_str("isqrt(16)"), Some(TclValue::Int(4)));
        assert_eq!(eval_str("isqrt(17)"), Some(TclValue::Int(4)));
        // A `Float` operand must not fall to
        // `tcl_syntax::expr::mathfunc::dispatch`'s catch-all `None` (treated
        // as a domain error): real Tcl accepts one, truncating
        // toward zero first (`expr {isqrt(4.0)}` -> `2`, `isqrt(4.9)` -> `2`
        // same as `isqrt(4)`; confirmed tclsh8.6/9.0) — this const-folder
        // must fold the same value the real interpreter evaluates to, or a
        // W-series "simplify this constant expression" fix would propose a
        // wrong replacement.
        assert_eq!(eval_str("isqrt(4.0)"), Some(TclValue::Int(2)));
        assert_eq!(eval_str("isqrt(4.9)"), Some(TclValue::Int(2)));
        assert_eq!(eval_str("isqrt(-1.0)"), None); // domain error, same as isqrt(-1)
    }

    #[test]
    fn math_rand_and_srand_always_none() {
        // Non-deterministic — callers must not constant-fold.
        assert_eq!(eval_str("rand()"), None);
        assert_eq!(eval_str("srand(42)"), None);
    }

    #[test]
    fn math_unknown_function_is_none() {
        assert_eq!(eval_str("thereisnosuchfn(1)"), None);
    }
}
