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

//! Typed hook identifiers for compiler integration.
//!
//! Hooks let command-specific specialisation slot into lowering and
//! codegen without baking command names into the compiler. A command spec
//! stores a typed identifier; the compiler maps that identifier to its
//! algorithm. Identifiers are exhaustive enums so a new compiler pass cannot
//! accidentally accept an arbitrary integer. `tcl-registry` re-exports them
//! from its `hooks` module.

#[doc(hidden)]
#[macro_export]
macro_rules! source_catalogue_enum {
    ($(#[$attribute:meta])* pub enum $name:ident {
        $($(#[$variant_attribute:meta])* $variant:ident => ($order:expr, $summary:expr)),* $(,)?
    }) => {
        $(#[$attribute])* pub enum $name {
            $($(#[$variant_attribute])* $variant),*
        }
        impl $name {
            /// Stable authored source picker vocabulary, in presentation order.
            pub const SOURCE_PRESENTATION: &'static [(&'static str, &'static str)] = &{
                let mut rows = [("", ""); 0 $(+ { let _ = stringify!($variant); 1 })*];
                $(rows[$order] = (stringify!($variant), $summary);)*
                rows
            };
        }
    };
}

source_catalogue_enum! {
/// Typed identifier for a lowering specialisation.
///
/// The compiler keeps the implementations; the registry keeps the
/// catalogue of which command form picks which implementation.
/// Variants are stable enum members rather than bare integers so a
/// `match` on this type is exhaustively checked at every dispatcher
/// — adding a new hook here gives the compiler a deliberate
/// compile-time error until the new arm is implemented.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LoweringHookId {
    /// `expr <single-arg>` → typed expression IR.
    Expr => (0, "expr"),
    /// `return ?value?` with non-option, non-expanded args.
    Return => (1, "return"),
    /// `set name value` → typed assignment IR.
    Set => (2, "set"),
    /// `incr name ?amount?` → typed increment IR.
    Incr => (3, "incr"),
    /// `append` / `lappend name value...` — variable read-write.
    AppendOrLappend => (4, "append / lappend"),
    /// `unset ?-nocomplain? ?--? name...`.
    Unset => (5, "unset"),
    /// `global name...`.
    Global => (6, "global"),
    /// `variable name ?value?...`.
    Variable => (7, "variable"),
    /// `upvar ?level? otherVar localVar ...`.
    Upvar => (8, "upvar"),
    /// `proc name params body` — defines a procedure.  Lowered to a
    /// nested IR script + `Statement::Call` at the proc declaration
    /// site.
    Proc => (9, "proc"),
    /// `when EVENT ?priority N? body` — iRules event handler.
    /// Lowered the same shape as `proc` but indexed by event name.
    When => (10, "iRules when"),
    /// `namespace eval ns body` — runs the body in a separate
    /// namespace scope.
    NamespaceEval => (11, "namespace eval"),
    /// `if cond body ?elseif cond body ...? ?else body?` — typed
    /// conditional with `IfClause` arms + optional else body.
    If => (12, "if"),
    /// `switch ?options? subject pattern body ...` — typed multi-
    /// arm dispatch.
    Switch => (13, "switch"),
    /// `for init cond next body` — typed loop with init / cond /
    /// next / body scripts.
    For => (14, "for"),
    /// `while cond body` — typed loop.
    While => (15, "while"),
    /// `foreach varList listExpr body` — typed loop with iterator
    /// groups.
    Foreach => (16, "foreach"),
    /// `lmap varList listExpr body` — like `foreach` but collects
    /// each iteration's body result into a list.
    Lmap => (17, "lmap"),
    /// `foreachLine varName filename body` — Tcl 9.0 file-iteration
    /// loop (TIP 670).  Distinct from `Foreach` because the body
    /// runs against file lines, not a literal list — the lowerer
    /// uses a dedicated emitter (`lower_foreach_line`) that
    /// requires `&mut self` for proc-depth / const-map state.
    ForeachLine => (18, "foreach-line reader idiom"),
    /// `catch body ?resultVarName? ?optionsVarName?` — typed
    /// exception barrier.
    Catch => (19, "catch"),
    /// `try body ?on/trap handlers? ?finally body?` — typed try
    /// with handler clauses + optional finally.
    Try => (20, "try"),
    /// `dict <subcommand> ...` — dispatches to a per-subcommand
    /// emitter (see `CodegenHookId::Dict` for the codegen side).
    Dict => (21, "dict"),
    /// `eval ?arg ...?` — runtime barrier with optional static-body
    /// relaxation when the body is a brace-literal that passes the
    /// `body_has_dynamic_barrier` gate.
    Eval => (22, "eval"),
    /// `uplevel ?level? ?arg ...?` — runtime barrier with optional
    /// static-body relaxation under the same gate.
    Uplevel => (23, "uplevel"),
    /// `apply {{params} body ?ns?} ?arg ...?` — an anonymous lambda.
    /// Runs its body in a separate frame, so the call stays a runtime
    /// barrier; but a braced literal body is still walked (in a fresh
    /// frame) so nested `proc` definitions and other module-level
    /// effects register — like `NamespaceEval`, not the fully opaque
    /// default barrier.
    Apply => (24, "apply"),
    /// `array for {keyVar valueVar} arrayName body` (Tcl 9.0) — iterates
    /// the array's entries. Like `Apply`, the call stays a runtime barrier
    /// (C Tcl compiles it to an `invokeStk` of `::tcl::array::for` with the
    /// body pushed as an unparsed literal — it does **not** compile the body),
    /// but a braced literal body is walked in a fresh frame bound to the two
    /// loop variables so nested definitions register and the body is analysable.
    ArrayFor => (25, "array for"),
}
}

impl LoweringHookId {
    /// Stable compiler and Explorer spelling for this structural identity.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Expr => "expr",
            Self::Return => "return",
            Self::Set => "set",
            Self::Incr => "incr",
            Self::AppendOrLappend => "append-or-lappend",
            Self::Unset => "unset",
            Self::Global => "global",
            Self::Variable => "variable",
            Self::Upvar => "upvar",
            Self::Proc => "proc",
            Self::When => "when",
            Self::NamespaceEval => "namespace-eval",
            Self::If => "if",
            Self::Switch => "switch",
            Self::For => "for",
            Self::While => "while",
            Self::Foreach => "foreach",
            Self::Lmap => "lmap",
            Self::ForeachLine => "foreach-line",
            Self::Catch => "catch",
            Self::Try => "try",
            Self::Dict => "dict",
            Self::Eval => "eval",
            Self::Uplevel => "uplevel",
            Self::Apply => "apply",
            Self::ArrayFor => "array-for",
        }
    }
}

source_catalogue_enum! {
/// Typed identifier for a `TclVM` bytecode codegen specialisation.
///
/// Identifies which command shape gets a hand-written
/// emitter in the compiler's `TclVM` bytecode layer (the path that
/// matches C Tcl 9's `bytecode` output). The compiler's codegen
/// layer holds the per-variant emitter. Keep this enum in sync
/// with the dispatch table in
/// `tcl_codegen::codegen::emitter::bytecoded`; a new variant
/// here gives the compiler a compile-time match-exhaustion error
/// until the new arm is wired up.
///
/// **Note:** despite the historical name `CodegenHookId`, this
/// covers only the `TclVM` bytecode emitter. Other compiler backends
/// keep their specialisation registries with their emitters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CodegenHookId {
    /// `lassign list var1 ?var2 ...?`.
    Lassign => (0, "lassign"),
    /// `llength list`.
    Llength => (1, "llength"),
    /// `lrange list first last`.
    Lrange => (2, "lrange"),
    /// `linsert list index element ?element ...?`.
    Linsert => (3, "linsert"),
    /// `lset varname ?index ...? value`.
    Lset => (4, "lset"),
    /// `dict <subcommand> ...`.
    Dict => (5, "dict"),
    /// `array <subcommand> ...`.
    Array => (6, "array"),
    /// `namespace <subcommand> ...` — the `eval` form compiles to the
    /// ensemble-rewrite `invokeReplace` of `::tcl::namespace::eval`.
    Namespace => (7, "namespace"),
    /// `append varName ?value ...?`.
    Append => (8, "append"),
    /// `lappend varName ?value ...?`.
    Lappend => (9, "lappend"),
    /// `unset ?-nocomplain? ?--? ?varName ...?`.
    Unset => (10, "unset"),
    /// `tailcall command ?arg ...?`.
    Tailcall => (11, "tailcall"),
    /// `concat ?arg ...?`.
    Concat => (12, "concat"),
    /// `global ?varName ...?`.
    Global => (13, "global"),
    /// `upvar ?level? otherVar localVar ?otherVar localVar ...?`.
    Upvar => (14, "upvar"),
    /// Selected C Tcl 9.1 `uplevel` frame-evaluation operation.
    Uplevel => (15, "uplevel"),
    /// `set varName` — the one-word form, a load of the variable
    /// (`TclCompileSetCmd`).
    Set => (16, "set"),
    /// `array set arrayName list` — the command runs, its array a compiled
    /// local (`TclCompileArraySetCmd`; subcommand-keyed).
    ArraySet => (17, "array set"),
    /// `array unset arrayName` — the command runs, its array a compiled
    /// local; with a pattern `TclCompileArrayUnsetCmd` makes none
    /// (subcommand-keyed).
    ArrayUnset => (18, "array unset"),
    /// `variable name ?value name value ...?` — the command runs, the tail of
    /// each name a compiled local (`TclCompileVariableCmd`).
    Variable => (19, "variable"),
    /// `namespace upvar ns otherVar myVar ...` — the command runs, each
    /// `myVar` a compiled local (`TclCompileNamespaceUpvarCmd`;
    /// subcommand-keyed).
    NamespaceUpvar => (20, "namespace upvar"),
}
}

source_catalogue_enum! {
/// Typed identifier for an *inline* (value-position) bytecode codegen
/// specialisation.
///
/// Identifies which command shape gets a hand-written inline emitter
/// on the compiler's command-substitution / catch-body paths — the
/// `[cmd …]` value-position dispatch in
/// `tcl_codegen::codegen::cmd_subst::emit_inline_cmd_subst` and the
/// single-command catch/try-body dispatch in
/// `tcl_codegen::codegen::control_flow::emit_catch_body`. The
/// compiler owns the per-variant emitters (and their applicability
/// guards — arity / shape / proc-context); the registry stamps which
/// command form picks which emitter, exactly as [`CodegenHookId`]
/// does for the statement-position dispatch in
/// `tcl_codegen::codegen::emitter::bytecoded`. A new variant here
/// gives the compiler a compile-time match-exhaustion error until the
/// new arm is wired up. A dispatcher matches only the variants it
/// specialises in its own context — an unmatched variant falls to
/// that dispatcher's generic-invoke arm (e.g. [`Self::Break`] is
/// specialised in a catch body but generic in plain value position).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InlineCodegenHookId {
    /// `expr expression` — inline typed-expression compilation
    /// (value position and catch body).
    Expr => (0, "expr"),
    /// `incr varName ?increment?` — LVT / stack increment.
    Incr => (1, "incr"),
    /// `set varName` — the one-word form, a load of the variable
    /// (`TclCompileSetCmd`).
    Set => (25, "set"),
    /// `info exists varName` — `existScalar` / `existStk`
    /// (subcommand-keyed: stamped on `info`'s `exists` subcommand).
    InfoExists => (2, "info exists"),
    /// Native absolute trivial `info commands` compiler operation.
    InfoCommandsResolve => (7, "info commands absolute literal"),
    /// Native stack-level introspection.
    InfoLevel => (3, "info level"),
    /// Return the namespace of the currently executing native activation.
    NamespaceCurrent => (4, "namespace current"),
    /// Resolve a command's imported origin after evaluating its name operand.
    NamespaceOrigin => (5, "namespace origin name"),
    /// Native literal namespace-scoped prefix builder.
    NamespaceCode => (6, "namespace code literal-script"),
    /// `string <subcommand> …` — per-subcommand string ops with an
    /// FQN `::tcl::string::*` invoke fallback.
    String => (8, "string"),
    /// `lindex list index ?index …?`.
    Lindex => (9, "lindex"),
    /// `lrange list first last`.
    Lrange => (10, "lrange"),
    /// `lreplace list first last ?element …?`.
    Lreplace => (11, "lreplace"),
    /// `linsert list index ?element …?`.
    Linsert => (12, "linsert"),
    /// `regexp ?-nocase? ?--? pattern subject`.
    Regexp => (13, "regexp"),
    /// `list ?arg …?` (non-expanding form).
    List => (14, "list"),
    /// `array <subcommand> …` — `exists` / `names` / `size` forms.
    Array => (15, "array"),
    /// `dict get dictionary ?key …?` (subcommand-keyed: stamped on
    /// `dict`'s `get` subcommand).
    DictGet => (16, "dict get"),
    /// `catch body ?resultVar? ?optionsVar?` — inline
    /// `beginCatch4`/`endCatch` sequence.
    Catch => (17, "catch"),
    /// `return ?-code C? ?-level L? ?value?` inside a catch body —
    /// `returnImm` with compile-time-folded code/level.
    Return => (18, "return"),
    /// `error message ?info? ?code?` inside a catch/try body —
    /// `returnImm 1 0`.
    Error => (19, "error"),
    /// `break` inside a catch body — the `break` opcode.
    Break => (20, "break"),
    /// `continue` inside a catch body — the `continue` opcode.
    Continue => (21, "continue"),
    /// Suspend the current coroutine with zero or one produced value.
    Yield => (23, "yield"),
    /// Suspend and relay an invocation in the coroutine's current namespace.
    YieldTo => (24, "yieldto"),
    /// `try body on error {var} handler` inside a catch body —
    /// inline two-range catch/handler sequence.
    Try => (22, "try"),
    /// `string is class ?-strict? string` — `strclass` and the numeric
    /// checks `TclCompileStringIsCmd` compiles (subcommand-keyed).
    StringIs => (26, "string is"),
    /// `string match ?-nocase? pattern string` — `streq` for a literal
    /// pattern with no glob character, else `strmatch`
    /// (`TclCompileStringMatchCmd`; subcommand-keyed).
    StringMatch => (27, "string match"),
    /// `string replace string first last ?newString?` — the forms
    /// `TclCompileStringReplaceCmd` settles on literal indices, else
    /// `strreplace` (subcommand-keyed).
    StringReplace => (28, "string replace"),
    /// `string trim string ?chars?` — `strtrim` (`TclCompileStringTrimCmd`;
    /// subcommand-keyed).
    StringTrim => (29, "string trim"),
    /// `string trimleft string ?chars?` — `strtrimLeft`
    /// (`TclCompileStringTrimLCmd`; subcommand-keyed).
    StringTrimLeft => (30, "string trimleft"),
    /// `string trimright string ?chars?` — `strtrimRight`
    /// (`TclCompileStringTrimRCmd`; subcommand-keyed).
    StringTrimRight => (31, "string trimright"),
}
}
