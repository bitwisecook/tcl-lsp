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

//! Argument roles — what role each argument plays in a command.

use crate::documentation::{DocumentationAnnotation, DocumentationCarrier, DocumentationExample};

/// Build one registry-owned worked example.
///
/// The first form names the carrier — the one word in the snippet that *is*
/// the thing being described. The second is for a flow with no single
/// carrying token. Both keep the annotation table in a `const` so the whole
/// example is a compile-time value.
macro_rules! worked_example {
    ($code:literal; carrier ($carrier_line:literal, $carrier_needle:literal); $(($line:literal, $needle:literal, $label:literal)),+ $(,)?) => {{
        const ANNOTATIONS: &[DocumentationAnnotation] =
            &[$(DocumentationAnnotation::new($line, $needle, $label)),+];
        DocumentationExample::with_carrier(
            $code,
            DocumentationCarrier::new($carrier_line, $carrier_needle),
            ANNOTATIONS,
        )
    }};
    ($code:literal; $(($line:literal, $needle:literal, $label:literal)),+ $(,)?) => {{
        const ANNOTATIONS: &[DocumentationAnnotation] =
            &[$(DocumentationAnnotation::new($line, $needle, $label)),+];
        DocumentationExample::new($code, ANNOTATIONS)
    }};
}

/// What role an argument plays in a command invocation.
///
/// Used by the compiler, analyser, and LSP features to understand
/// which arguments are scripts to recurse into, which are variable
/// names, which are expressions, etc. Consumers query roles via the
/// registry — never by matching on command names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ArgRole {
    /// Tcl script body — recursively analysed.
    Body,
    /// A braced word that **looks** like a script and is deliberately never
    /// treated as one: retained-verbatim data that a reader folds like a body
    /// and that no analysis descends into.
    ///
    /// Distinct from [`Self::Body`] on exactly the axis every script consumer
    /// asks about ([`Self::carries_script`] is `false`), and from
    /// [`Self::Value`] on the axis a *presentation* consumer asks about
    /// ([`Self::folds_as_block`] is `true`). `Value` would lose the fold and
    /// invite a formatter to reflow the bytes; `Body` would put the word in
    /// the reference graph, the call-hierarchy, the callback-surface inventory
    /// and the unresolved-command pass — claiming an execution that never
    /// happens.
    ///
    /// `SslicTcl`'s `predicate { … }` is the case that motivated it: the
    /// vocabulary's whole never-evaluated guarantee is that the loader stores
    /// the braced word's exact inner text and neither parses, analyses, nor
    /// runs it. A future vocabulary may learn to evaluate it; until one does,
    /// describing it as executable is a claim the implementation does not
    /// make.
    ///
    /// Stamp it only where the bytes are genuinely inert *here*. A script that
    /// some other command will later `eval` is a [`Self::Body`] or a
    /// [`Self::CommandPrefix`] at the position that runs it.
    OpaqueScript,
    /// Expression (`expr` sub-language).
    Expr,
    /// Variable name written by the command (`set`, `incr`, `lassign`).
    VarWrite,
    /// Variable name read without modification (`info exists`, `array get`).
    VarRead,
    /// A word naming the variable **cell an alias links to**, in the frame or
    /// namespace the command selects, without reading or writing its value:
    /// the `otherVar` of `upvar` and `namespace upvar`.
    ///
    /// Distinct from [`Self::VarRead`] because the link reads nothing and
    /// normally names no local: `namespace upvar ::ns other local` links
    /// `::ns::other`, and `upvar 1 other local` the caller's `other`, so neither
    /// reads or defines a local `other` ([`Self::names_variable`] is `false`).
    /// A `$v` inside the word is still an ordinary read of `v`. A consumer
    /// asking which words can spell a cell (the rename hazard scan) reads this
    /// role beside `VarWrite` and `VarRead`.
    VarCell,
    /// Loop variable-binding list evaluated once before the body
    /// (`dict for {k v} …`, `dict map {k v} …`).
    LoopVarList,
    /// Procedure parameter list.
    ParamList,
    /// A procedure's **static-variable list** — Jim's `proc name args ?statics?
    /// body`. Each element is a bare `name`, a `{name value}` pair, or (from
    /// Jim 0.83) `&name`; every one declares a variable that persists across
    /// calls and is visible in the body without being an argument.
    ///
    /// Distinct from [`Self::ParamList`] on the question a call-site check
    /// asks: statics are never supplied by the caller, so they add nothing
    /// to the procedure's arity.
    StaticVarList,
    /// Symbolic name (proc name, namespace name).
    Name,
    /// Pattern or regex.
    Pattern,
    /// Switch/flag option.
    Option,
    /// Generic value argument.
    Value,
    /// The subcommand word (e.g. `"length"` in `string length`).
    Subcommand,
    /// The `--` option terminator.
    OptionTerminator,
    /// A `format` %-string — the printf-style mini-language whose
    /// conversions are version-gated (the §6 argument-DSL rung of the
    /// dialect-profile model; `%b` is 8.6+, `%ll…u` is 9.0+).
    FormatString,
    /// A `scan` %-string — same rung as [`ArgRole::FormatString`], with
    /// scan's conversion set (`%b` is 8.6+).
    ScanFormat,
    /// Channel identifier (`stdout`, `stdin`, channel ID).
    Channel,
    /// List/string index expression.
    Index,
    /// A structural keyword word — `if`'s `then`/`elseif`/`else`,
    /// `try`'s `on`/`trap`/`finally`. These sit at argument positions
    /// (not the command-name slot), so the semantic-token layer marks
    /// them with this role to highlight them as keywords rather than
    /// strings. Adding `Keyword` to a position that previously had no
    /// role is inert for every other role consumer — they filter by the
    /// roles they care about.
    Keyword,
    /// A command prefix — a partial command whose first word is a command
    /// name, invoked at runtime with further arguments appended (`lsort
    /// -command cmdPrefix`, trace callbacks).  Distinct from `Body` (a
    /// complete script to recurse) and from a generic `Value`: the first word
    /// is a callable reference, not a script — marking such a value `Body`
    /// would wrongly recurse a bareword proc name as a script.
    ///
    /// A first-class command **reference**: the compiler records the prefix
    /// head as a call site (highlighting, find-references, call graph,
    /// call-hierarchy, dead-code, W123) and — via the paired
    /// [`AppendedArity`] — checks the callback's arity.  The number of args
    /// the calling command appends lives in the registry beside the role
    /// (`CommandSpec::command_prefixes` / `command_prefix_resolver`, or an
    /// option's [`crate::hover::OptionArg::appended_arity`]), never in the
    /// compiler.
    CommandPrefix,
    /// A bare command **name** held as a data argument — introspected or
    /// manipulated, never invoked here.  Unlike [`Self::CommandPrefix`] the
    /// word is the *whole* name (no arguments are appended and no callback
    /// arity applies): `info body PROC` / `info args PROC` / `info default
    /// PROC` read a proc, `namespace origin NAME` resolves one.  Like
    /// `CommandPrefix` it is a first-class command **reference** — the
    /// compiler records the word as a call site so find-references /
    /// go-to-definition / rename / call-hierarchy reach the named command —
    /// but it carries no arity to check.  The named command **must exist**
    /// for the introspection to succeed (C errors otherwise), so the
    /// reference participates in the W123 unresolved-command pass.
    CommandName,
    /// A bare command name held as data by an existence **probe** — the
    /// command legitimately may not exist (`namespace which -command NAME`
    /// returns `""` for an unknown name; an exact, pattern-free
    /// `info commands NAME` returns an empty list).  Identical navigation
    /// semantics to [`Self::CommandName`] — the word is a first-class,
    /// exactly-writable command reference for find-references /
    /// go-to-definition / rename — but the **existence policy differs**:
    /// the reference must never feed the W123 unresolved-command pass
    /// (reference identity and existence assertion are
    /// orthogonal, and a probe asserts nothing).
    CommandNameProbe,
    /// An anonymous-lambda **literal** — Tcl's `apply` argument shape, a
    /// `{argList body ?namespace?}` list rather than a plain script.
    ///
    /// Distinct from [`Self::Body`]: a `Body`-role argument *is* the script
    /// directly, walked by re-segmenting its own text. A `LambdaLiteral`
    /// argument is one level removed — it is a 2- or 3-element Tcl **list**
    /// whose element 0 is a parameter list ([`Self::ParamList`] shape, not
    /// code) and element 1 is the actual body script; an optional element 2
    /// names the namespace the body runs in. A consumer that recurses
    /// [`Self::Body`] arguments directly would mis-segment the whole
    /// `{argList} {body}` pair as if it were script source. Every command
    /// declaring this role is dispatched identically by
    /// [`Self::carries_script`] callers: split the list, walk element 0 as a
    /// parameter list and element 1 as a body, leave the rest verbatim.
    ///
    /// `apply` is the only built-in with this shape today, but the role is
    /// named for the *shape*, not the command — a future command sharing it
    /// (or `apply` reached indirectly, e.g. quoted through `[list apply
    /// {…} $x]`) is recognised the same way, with no command-name check in
    /// the consumer.
    LambdaLiteral,
    /// A word that names a **namespace** — `namespace children ::tomato`,
    /// `namespace exists ::x`, `namespace delete ::a ::b`, `namespace eval
    /// NS body`, `namespace inscope NS script`, `namespace upvar NS v local`.
    ///
    /// A first-class namespace **reference**: the compiler records the word
    /// as a namespace occurrence so go-to-definition / hover / find-references
    /// reach the `namespace eval` block(s) that declare it.
    /// Namespaces are their own symbol space in Tcl — disjoint from commands
    /// and from variables — so this is neither
    /// [`Self::CommandName`] nor [`Self::VarRead`]; a consumer that treated a
    /// namespace word as either would resolve `namespace exists ::tomato` to
    /// an unrelated same-named proc.
    ///
    /// The word may be written **relative**, and then it roots against the
    /// call site's own current namespace, exactly as Tcl resolves it
    /// (tclsh 9.0.4 and 8.6.16, byte-identical: inside `namespace eval
    /// ::outer`, `namespace exists inner` finds `::outer::inner` and the
    /// global `namespace exists inner` does not).
    ///
    /// Deliberately **not** stamped on positions that merely *look* like
    /// namespace words: `namespace qualifiers` / `namespace tail` take an
    /// arbitrary string (`namespace tail a::b` answers `b` whether or not
    /// `::a` exists), `namespace import` / `export` / `forget` take glob
    /// **patterns**, `namespace origin` / `which` take command names, and
    /// `namespace code` takes a script.
    ///
    /// Whether the named namespace has to *exist* is the subcommand's
    /// business, not the role's: `namespace exists` probes (`0` for an
    /// unknown name), while `namespace children` / `delete` error
    /// (`namespace "::never" not found`, rc 1, on both interpreters). The
    /// role carries navigation identity only, the same split
    /// [`Self::CommandName`] / [`Self::CommandNameProbe`] draw for commands.
    NamespaceName,
    /// A word consumed **purely as a boolean** — the command runs it through
    /// `Tcl_GetBooleanFromObj` (or the Tcl-level equivalent) and its bytes
    /// are never otherwise observable, so every accepted spelling of the same
    /// truth value is interchangeable.
    ///
    /// That interchangeability is the whole point: it is what lets the
    /// formatter's canonical-boolean rewrite turn `-strict yes` into
    /// `-strict true` without changing behaviour, and what lets completion
    /// and hover offer the boolean vocabulary
    /// ([`crate::abbrev::BOOLEAN_KEYWORDS`]) at the position. Before this
    /// role the fact had to be *inferred* from an option's declared value set
    /// happening to enumerate the boolean words, which covered two options in
    /// the whole registry.
    ///
    /// Stamp it only where the bytes truly do not escape. A value that is
    /// stored and later compared as a string (`set flag yes` … `$flag eq
    /// "yes"`), or echoed back by an introspection subcommand, is **not** in
    /// this role — `true` and `yes` are different strings even though both
    /// are truthy.
    ///
    /// tclsh-proof (8.6.16 / 9.0.4): `fconfigure $c -blocking` accepts every
    /// spelling and reports back the canonical integer —
    /// `chan configure $c -blocking yes; chan configure $c -blocking` → `1`,
    /// and `-blocking tru` → `1` as well (prefix matching, per
    /// [`crate::abbrev::boolean_table`]).
    Boolean,
    /// A word consumed as **either** a boolean or a number — `0` and `1` are
    /// valid integers as well as booleans, so a consumer cannot tell which
    /// language the author meant and must leave the bytes alone.
    ///
    /// Distinct from [`Self::Boolean`] precisely so a rewriting consumer
    /// abstains here by construction rather than by a guess: the formatter's
    /// canonical-boolean rewrite would turn a deliberate `1` into `true` at a
    /// position where the command reads a count.
    NumericOrBoolean,
    /// The word that becomes the command's **own result** — `return $w`
    /// completes the enclosing procedure or method with `$w`.
    ///
    /// The role exists so an analysis can *prove* what a body hands back
    /// without naming `return`: the only consumer today is the metaclass
    /// `unknown`-dispatch proof, which must establish that
    /// `[Widget .w]` yields `.w` rather than assume it.
    ///
    /// Stamp it only on a word whose bytes really are the result, unchanged.
    /// `return`'s own resolver therefore emits it **only** for the bare
    /// one-word form: `return -code error $msg` completes exceptionally with
    /// `$msg` as an error payload, and `return -level 0 $v` completes the
    /// *caller* — neither is "this command's result is that word", so neither
    /// carries the role.
    Result,
}

impl ArgRole {
    /// Every variant, so a consumer can assert it handles the whole space
    /// rather than the subset it happened to think of.
    pub const ALL: &'static [Self] = &[
        Self::Body,
        Self::OpaqueScript,
        Self::Expr,
        Self::VarWrite,
        Self::VarRead,
        Self::VarCell,
        Self::LoopVarList,
        Self::ParamList,
        Self::StaticVarList,
        Self::Name,
        Self::Pattern,
        Self::Option,
        Self::Value,
        Self::Subcommand,
        Self::OptionTerminator,
        Self::FormatString,
        Self::ScanFormat,
        Self::Channel,
        Self::Index,
        Self::Keyword,
        Self::CommandPrefix,
        Self::CommandName,
        Self::CommandNameProbe,
        Self::LambdaLiteral,
        Self::NamespaceName,
        Self::Result,
        Self::Boolean,
        Self::NumericOrBoolean,
    ];

    /// Whether a word in this role is consumed **purely as a boolean**, so
    /// every accepted spelling of the same truth value is interchangeable.
    ///
    /// The one place that answers "is this word consumed as a boolean" —
    /// the formatter's canonical-boolean rewrite, completion's value list,
    /// and hover all read it, so they cannot drift apart. Deliberately
    /// `false` for [`Self::NumericOrBoolean`]: that position also accepts an
    /// integer, and `0`/`1` belong to both languages.
    #[must_use]
    pub const fn consumes_boolean(self) -> bool {
        matches!(self, Self::Boolean)
    }

    /// Whether an argument in this role carries **executable Tcl** that a
    /// consumer walking the code must descend into.
    ///
    /// The one place that answers this question. Every walker that recurses
    /// into code — the semantic-token walker, the iRules object-reference
    /// walker — reads it, so they cannot drift apart about what counts as
    /// executable.
    ///
    /// The match is exhaustive on purpose: a new [`ArgRole`] that can hold a
    /// script fails to compile until someone decides which side it falls on.
    /// Leaving that decision to each walker's own judgement is the hazard
    /// this closes: an object referenced only from a `switch` arm could
    /// otherwise go invisible to the reference graph that `bigip-cleanup`
    /// decides deletions from, because a clause list is not an
    /// [`ArgRole::Body`] and nothing descends into it (see
    /// [`crate::CommandSpec::case_list`], which carries the scripts a role
    /// cannot).
    ///
    /// [`ArgRole::Body`] is a complete script. [`ArgRole::Expr`] is not, but the
    /// `[…]` substitutions inside it are, and they run with the same effects a
    /// body's would — so both are walked.
    ///
    /// [`ArgRole::CommandPrefix`] is deliberately *not* script-bearing: its
    /// first word is a callable **reference**, not code. Recursing it would read
    /// a bareword proc name as a script. Nor is [`ArgRole::OpaqueScript`],
    /// whose word is script-*shaped* data that nothing here ever runs.
    #[must_use]
    pub const fn carries_script(self) -> bool {
        match self {
            Self::Body | Self::Expr | Self::LambdaLiteral => true,
            Self::OpaqueScript
            | Self::CommandPrefix
            | Self::CommandName
            | Self::CommandNameProbe
            | Self::VarWrite
            | Self::VarRead
            | Self::VarCell
            | Self::LoopVarList
            | Self::ParamList
            | Self::StaticVarList
            | Self::Name
            | Self::Pattern
            | Self::Option
            | Self::Value
            | Self::Subcommand
            | Self::OptionTerminator
            | Self::FormatString
            | Self::ScanFormat
            | Self::Channel
            | Self::Index
            | Self::NamespaceName
            | Self::Result
            | Self::Boolean
            | Self::NumericOrBoolean
            | Self::Keyword => false,
        }
    }

    /// Whether an argument in this role is a **braced block a reader can
    /// collapse** — the question folding asks, which is not the question
    /// analysis asks.
    ///
    /// [`Self::Body`] is both foldable and executable; [`Self::OpaqueScript`]
    /// is foldable and inert. Keeping the two questions apart is the whole
    /// reason the second role exists, and reading this rather than testing for
    /// `Body` is what stops a folding consumer from silently deciding the
    /// answer for itself.
    ///
    /// The match is exhaustive on purpose: a new [`ArgRole`] that can hold a
    /// braced block fails to compile until someone decides which side it falls
    /// on.
    #[must_use]
    pub const fn folds_as_block(self) -> bool {
        match self {
            Self::Body | Self::OpaqueScript => true,
            Self::Expr
            | Self::LambdaLiteral
            | Self::CommandPrefix
            | Self::CommandName
            | Self::CommandNameProbe
            | Self::VarWrite
            | Self::VarRead
            | Self::VarCell
            | Self::LoopVarList
            | Self::ParamList
            | Self::StaticVarList
            | Self::Name
            | Self::Pattern
            | Self::Option
            | Self::Value
            | Self::Subcommand
            | Self::OptionTerminator
            | Self::FormatString
            | Self::ScanFormat
            | Self::Channel
            | Self::Index
            | Self::NamespaceName
            | Self::Result
            | Self::Boolean
            | Self::NumericOrBoolean
            | Self::Keyword => false,
        }
    }

    /// Whether an argument in this role **is** a variable name — the word's
    /// own text names a cell the command reads or writes, rather than being a
    /// value, a script, a pattern, or a command reference.
    ///
    /// The one place that answers this question, so the consumers that need
    /// it cannot drift apart: the analyser's reference recorder (a `VarRead`
    /// word is a genuine use site of the named cell — `puts [set m]` /
    /// `info exists m` read `m` exactly as `$m` does), the dead-store
    /// suppressor's command-substitution scan (a **braced** word in this role
    /// is a *literal* name, so a `$x` inside it is part of that name and not
    /// a read of `x`), and the cursor resolver that answers
    /// which cell a brace-quoted name word denotes.
    ///
    /// [`Self::LoopVarList`] is deliberately excluded: that word is a *list*
    /// of names, not one name, so a consumer must split it before it has a
    /// variable name at all. So is [`Self::VarCell`]: the link reads nothing,
    /// and its cell normally lives in another frame or namespace, so a local
    /// read there would invent a W210 for a name this frame never uses. The
    /// match is exhaustive on purpose — a new role that names a variable fails
    /// to compile until someone decides.
    #[must_use]
    pub const fn names_variable(self) -> bool {
        match self {
            Self::VarWrite | Self::VarRead => true,
            Self::VarCell
            | Self::Body
            | Self::OpaqueScript
            | Self::Expr
            | Self::LambdaLiteral
            | Self::CommandPrefix
            | Self::CommandName
            | Self::CommandNameProbe
            | Self::LoopVarList
            | Self::ParamList
            | Self::StaticVarList
            | Self::Name
            | Self::Pattern
            | Self::Option
            | Self::Value
            | Self::Subcommand
            | Self::OptionTerminator
            | Self::FormatString
            | Self::ScanFormat
            | Self::Channel
            | Self::Index
            | Self::NamespaceName
            | Self::Result
            | Self::Boolean
            | Self::NumericOrBoolean
            | Self::Keyword => false,
        }
    }

    /// Whether a **brace-quoted** word in this role is nonetheless evaluated —
    /// as script or as an expression — in the **calling frame**, so a `$name`
    /// written inside it is a genuine read at this call site.
    ///
    /// Tcl performs no substitution on a braced word: `puts {$y}` prints the
    /// two characters `$y` and reads nothing (tclsh 9.0.4 / 8.6.16 agree).
    /// Whether the *callee* then evaluates that text, and in whose frame, is
    /// a per-role fact — which is exactly what this answers, and the one
    /// place that answers it. `expr {$a + $b}` and `if {$c} {…}` re-evaluate
    /// their braced word where the caller's variables are in scope, so the
    /// names inside are read here and now. Everything else — a pattern, a
    /// format string, a channel, a plain value, a deferred command prefix —
    /// consumes the word as inert data, or evaluates it later, elsewhere, or
    /// never.
    ///
    /// [`Self::LambdaLiteral`] is `false` on purpose: `apply {{} {puts $x}}`
    /// runs in a **fresh** frame, so nothing inside it reads the caller's
    /// `x` (tclsh 9.0.4 / 8.6.16: `set x 7; apply {{} {puts $x}}` errors
    /// with `can't read "x": no such variable`).
    ///
    /// The match is exhaustive on purpose: a new role that carries
    /// caller-frame code fails to compile until someone decides which side
    /// it falls on.
    #[must_use]
    pub const fn braced_word_evaluated_in_frame(self) -> bool {
        match self {
            Self::Body | Self::Expr => true,
            Self::OpaqueScript
            | Self::LambdaLiteral
            | Self::CommandPrefix
            | Self::CommandName
            | Self::CommandNameProbe
            | Self::VarWrite
            | Self::VarRead
            | Self::VarCell
            | Self::LoopVarList
            | Self::ParamList
            | Self::StaticVarList
            | Self::Name
            | Self::Pattern
            | Self::Option
            | Self::Value
            | Self::Subcommand
            | Self::OptionTerminator
            | Self::FormatString
            | Self::ScanFormat
            | Self::Channel
            | Self::Index
            | Self::NamespaceName
            | Self::Result
            | Self::Boolean
            | Self::NumericOrBoolean
            | Self::Keyword => false,
        }
    }

    /// Whether this role identifies executable Tcl whose invocation phase can
    /// be described by [`crate::hover::ScriptTiming`].
    ///
    /// Unlike [`Self::carries_script`], this includes a command prefix: a
    /// prefix is not itself a complete script to recurse into, but it is an
    /// executable reference that may run now, later, or only be matched by a
    /// removal form. `Expr` is excluded because its substitutions execute as
    /// part of expression evaluation rather than as a callback slot.
    #[must_use]
    pub const fn has_script_timing(self) -> bool {
        matches!(self, Self::Body | Self::LambdaLiteral | Self::CommandPrefix)
    }

    /// A registry-owned Tcl program showing what a word in this role
    /// *causes* — which cell the analyser now knows is written, which word it
    /// follows into a body, which name it resolves, which diagnostic fires
    /// when it is wrong.
    ///
    /// The match is exhaustive on purpose: a role added later cannot compile
    /// until someone writes its example, so the Spec Studio never falls back
    /// to a generic snippet for it. Where one word in the snippet *is* the
    /// role-bearing word it is named as the carrier.
    #[must_use]
    #[expect(
        clippy::too_many_lines,
        reason = "one exhaustive closed-vocabulary documentation table; splitting it would weaken the compile gate"
    )]
    pub const fn example(self) -> DocumentationExample {
        match self {
            Self::Body => worked_example!(
                "set ready 1\nif {$ready} { set outcome accepted }\nputs $outcome";
                carrier (1, "{ set outcome accepted }");
                (0, "ready 1", "supplies the tested value"),
                (1, "{ set outcome accepted }", "is re-segmented and analysed as script in this frame"),
                (2, "$outcome", "resolves to the write found inside it"),
            ),
            Self::OpaqueScript => worked_example!(
                "check legacy-suite {\n    predicate { [string match *RC4* $suite] }\n}";
                carrier (1, "{ [string match *RC4* $suite] }");
                (0, "check legacy-suite", "opens the declarative block"),
                (1, "predicate", "stores the braced word verbatim and never evaluates it"),
                (1, "[string match *RC4* $suite]", "folds like code but is analysed as data: no reference, no call site, no W123"),
            ),
            Self::Expr => worked_example!(
                "set count 4\nset doubled [expr {$count * 2}]\nputs $doubled";
                carrier (1, "{$count * 2}");
                (0, "count 4", "supplies the operand"),
                (1, "{$count * 2}", "is braced, yet evaluated in the caller's frame, so $count is a read here"),
                (2, "$doubled", "receives the numeric answer"),
            ),
            Self::VarWrite => worked_example!(
                "set pair {3 4}\nlassign $pair width height\nputs [expr {$width * $height}]";
                carrier (1, "width");
                (0, "{3 4}", "supplies the values"),
                (1, "width height", "name the cells this call writes, so both are defined from here"),
                (2, "$width * $height", "reads resolve to those writes rather than reporting W210"),
            ),
            Self::VarRead => worked_example!(
                "set token secret\nset present [info exists token]\nputs $present";
                carrier (1, "token");
                (0, "token secret", "writes the cell"),
                (1, "token", "is a bare use of that cell, exactly as $token would be, so the write is not a W220 dead store"),
                (2, "$present", "observes 1"),
            ),
            Self::VarCell => worked_example!(
                "namespace eval ::pkg { variable version 1 }\nproc show {} { namespace upvar ::pkg version v; puts $v }";
                carrier (1, "version");
                (0, "variable version 1", "creates the cell ::pkg::version"),
                (1, "version", "names that cell without reading it: no local called version is read or created"),
                (1, "puts $v", "reads ::pkg::version through the local the link binds"),
            ),
            Self::LoopVarList => worked_example!(
                "set pairs {a 1 b 2}\nforeach {key value} $pairs { puts \"$key=$value\" }";
                carrier (1, "{key value}");
                (0, "{a 1 b 2}", "supplies the elements"),
                (1, "{key value}", "is split into names, each rebound once per iteration"),
                (1, "$key=$value", "reads the cells the list declared"),
            ),
            Self::ParamList => worked_example!(
                "proc area {width height} { expr {$width * $height} }\nputs [area 3 4]";
                carrier (0, "{width height}");
                (0, "{width height}", "declares the locals the body may read"),
                (0, "$width * $height", "reads those locals"),
                (1, "area 3 4", "must supply exactly two words or reports E002/E003"),
            ),
            Self::StaticVarList => worked_example!(
                "proc counter {} {{n 0}} { incr n }\nputs [counter]\nputs [counter]";
                carrier (0, "{{n 0}}");
                (0, "{{n 0}}", "declares n, initialised once when the proc is defined and kept between calls"),
                (0, "incr n", "reads and writes that persistent cell, so it is not a read before set"),
                (1, "counter", "supplies no argument for n: a static never adds to the arity"),
            ),
            Self::Name => worked_example!(
                "proc greet {who} { puts \"hello $who\" }\ngreet Ada";
                carrier (0, "greet");
                (0, "proc", "adds a definition"),
                (0, "greet", "is the symbol it is registered under, not a value"),
                (1, "greet Ada", "resolves to that definition instead of reporting W123"),
            ),
            Self::Pattern => worked_example!(
                "set host [gets stdin]\nif {[regexp {^[a-z.]+$} $host]} { puts valid }";
                carrier (1, "{^[a-z.]+$}");
                (0, "[gets stdin]", "supplies the subject"),
                (1, "{^[a-z.]+$}", "is parsed as regex syntax, so its $ anchors rather than substitutes, and is checked for W303 backtracking"),
                (1, "puts valid", "runs only on a match"),
            ),
            Self::Option => worked_example!(
                "command lsort {\n    option -integer -detail {Compare as integers.}\n}";
                carrier (1, "-integer");
                (0, "command lsort", "describes the command the flag belongs to"),
                (1, "-integer", "is the flag word itself, matched by its dash-led spelling and never read as a value"),
                (1, "{Compare as integers.}", "becomes its hover text"),
            ),
            Self::Value => worked_example!(
                "values sort-modes {\n    value ascii -detail {Compare as strings.}\n    value integer -min-tcl 8.5\n}";
                carrier (1, "ascii");
                (0, "values sort-modes", "opens a closed vocabulary"),
                (1, "ascii", "is plain data: not a script, a variable, or a reference, so nothing is resolved or recursed"),
                (2, "-min-tcl 8.5", "gates the second member by version"),
            ),
            Self::Subcommand => worked_example!(
                "set word hello\nputs [string length $word]";
                carrier (1, "length");
                (1, "string", "is an ensemble"),
                (1, "length", "selects the member to run; a misspelling reports W001"),
                (1, "$word", "is that member's own first argument"),
            ),
            Self::OptionTerminator => worked_example!(
                "set mode [gets stdin]\nswitch -- $mode { -v {puts verbose} default {puts plain} }";
                carrier (1, "--");
                (0, "[gets stdin]", "may begin with a dash"),
                (1, "--", "ends option scanning, so the next word is the subject whatever it starts with; omit it and W304 fires"),
                (1, "-v {puts verbose}", "can then match a dash-led subject instead of being read as a flag"),
            ),
            Self::FormatString => worked_example!(
                "set count 5\nset text [format {%d items, %b in binary} $count $count]\nputs $text";
                carrier (1, "{%d items, %b in binary}");
                (0, "count 5", "supplies the values"),
                (1, "{%d items, %b in binary}", "is parsed as %-conversions, each consuming one following word"),
                (1, "%b", "needs Tcl 8.6+ and reports W138 below that floor"),
                (2, "$text", "carries the rendered text"),
            ),
            Self::ScanFormat => worked_example!(
                "set line \"42 apples\"\nscan $line {%d %s} count fruit\nputs \"$count $fruit\"";
                carrier (1, "{%d %s}");
                (0, "42 apples", "supplies the input text"),
                (1, "{%d %s}", "is parsed as conversions that read the input rather than render it"),
                (1, "count fruit", "are written, one per conversion"),
                (2, "$count $fruit", "observe 42 and apples"),
            ),
            Self::Channel => worked_example!(
                "set log [open events.log w]\nputs $log started\nclose $log";
                carrier (1, "$log");
                (0, "open events.log w", "returns a handle"),
                (1, "$log", "must be an open handle here; any other value reports W126"),
                (2, "close $log", "releases it"),
            ),
            Self::Index => worked_example!(
                "command lassign {\n    arg 0 -role Value\n    arg 1 -role VarWrite\n}";
                carrier (1, "0");
                (1, "arg", "declares the facts about one position"),
                (1, "0", "is a position, counted from just after the command name, not a value"),
                (2, "1", "addresses the next position"),
            ),
            Self::Keyword => worked_example!(
                "set ready 0\nif {$ready} { puts go } else { puts wait }";
                carrier (1, "else");
                (0, "ready 0", "supplies the tested value"),
                (1, "else", "is a fixed structural word, highlighted as such and never read as a string or a script"),
                (1, "{ puts wait }", "is the block that word introduces"),
            ),
            Self::CommandPrefix => worked_example!(
                "proc byLength {a b} { expr {[string length $a] - [string length $b]} }\nputs [lsort -command byLength {pear fig apple}]";
                carrier (1, "byLength");
                (0, "{a b}", "accepts the two words each call appends"),
                (1, "byLength", "is a callable reference, not a script: recorded as a call site, so find-references reaches the proc"),
                (1, "lsort -command", "appends two elements per comparison, and the arity checker holds the reference to that"),
            ),
            Self::CommandName => worked_example!(
                "proc greet {} { puts hello }\nputs [info body greet]";
                carrier (1, "greet");
                (0, "proc greet", "defines the command"),
                (1, "greet", "is the whole name held as data, never invoked: rename and go-to-definition still reach it"),
                (1, "info body", "reads that proc, so the name must exist or W123 reports it"),
            ),
            Self::CommandNameProbe => worked_example!(
                "if {[namespace which -command helper] eq \"\"} { proc helper {} {} }\nhelper";
                carrier (0, "helper");
                (0, "-command helper", "asks whether the command exists; an empty answer is legitimate, so W123 stays silent"),
                (0, "proc helper {} {}", "defines it only when missing"),
                (1, "helper", "calls it, and find-references from here reaches the probed word too"),
            ),
            Self::LambdaLiteral => worked_example!(
                "set n 21\nputs [apply {{x} {expr {$x * 2}}} $n]";
                carrier (1, "{{x} {expr {$x * 2}}}");
                (1, "{x}", "element 0 is walked as a parameter list, not as script"),
                (1, "$n", "is bound to x when the lambda runs"),
                (1, "{expr {$x * 2}}", "element 1 is the body, run in a fresh frame where x is that parameter"),
            ),
            Self::NamespaceName => worked_example!(
                "namespace eval ::app { variable ready 1 }\nputs [namespace exists ::app]";
                carrier (1, "::app");
                (0, "namespace eval ::app", "declares the namespace"),
                (1, "::app", "resolves in the namespace symbol space, so go-to-definition reaches that eval block and never a same-named proc or variable"),
                (1, "namespace exists", "answers 1"),
            ),
            Self::Boolean => worked_example!(
                "set sock [socket example.test 80]\nfconfigure $sock -blocking yes\nputs [fconfigure $sock -blocking]";
                carrier (1, "yes");
                (0, "[socket example.test 80]", "opens the channel"),
                (1, "yes", "is read only through Tcl_GetBoolean, so true, 1 and on mean the same here and the formatter may canonicalise it"),
                (2, "fconfigure $sock -blocking", "reports the canonical 1"),
            ),
            Self::NumericOrBoolean => worked_example!(
                "watchdog -validate 1\nwatchdog -validate yes";
                carrier (0, "1");
                (0, "-validate", "accepts a count or a truth value at the same position (no shipped command declares one, so watchdog stands in)"),
                (0, "1", "fits both readings, so no rewrite may touch it"),
                (1, "yes", "can only be a truth value, so canonical-boolean formatting may normalise it"),
            ),
            Self::Result => worked_example!(
                "proc make {w} { return $w }\nputs [make .top]";
                carrier (0, "$w");
                (0, "{w}", "binds the parameter"),
                (0, "$w", "is handed back unchanged as what the procedure yields"),
                (1, "[make .top]", "is therefore provably .top"),
            ),
        }
    }
}

/// A canonical finite set of exact callback argument counts.
///
/// Used when one registry-declared callback site can invoke the same prefix
/// with several non-contiguous arities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AppendedAritySet {
    counts: &'static [u8],
}

impl AppendedAritySet {
    /// Build a non-empty, strictly increasing set of exact appended counts.
    ///
    /// Keeping construction checked makes equality, hashing, iteration, and
    /// diagnostics deterministic without asking generic consumers to
    /// normalise registry data.
    #[must_use]
    pub const fn from_sorted_unique(counts: &'static [u8]) -> Self {
        assert!(!counts.is_empty(), "an appended-arity set cannot be empty");
        let mut index = 1;
        while index < counts.len() {
            assert!(
                counts[index - 1] < counts[index],
                "appended arities must be strictly increasing"
            );
            index += 1;
        }
        Self { counts }
    }

    /// The possible exact appended counts, in increasing order.
    #[must_use]
    pub const fn counts(self) -> &'static [u8] {
        self.counts
    }
}

/// How many arguments a command appends to a [`ArgRole::CommandPrefix`]
/// callback when it invokes it.
///
/// Sourced from C Tcl behaviour (`lsort -command` appends 2, `trace add
/// variable` appends 3, `socket -server` appends 3, …). Paired with a
/// `CommandPrefix` declaration so the arity checker can validate that the
/// referenced proc accepts `baked_args + appended` arguments, where
/// `baked_args` are any words already present in the prefix itself
/// (`{myCmp extra}` bakes one).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum AppendedArity {
    /// Exactly `n` args are appended (`lsort -command` → `Exactly(2)`).
    Exactly(u8),
    /// One count from a finite, non-contiguous set is appended. Every count in
    /// the set must be accepted by a statically checked callback (`trace add
    /// execution` with both `enter` and `leave` → `OneOf({2, 4})`).
    OneOf(AppendedAritySet),
    /// At least `n` args are appended; the maximum is unbounded or
    /// form-dependent (`regsub -command` → `AtLeast(1)`, variadic `interp
    /// alias` → `AtLeast(0)`).
    AtLeast(u8),
    /// The appended count can't be determined statically — no arity check.
    /// The default, so a bare `CommandPrefix` declaration is arity-inert.
    #[default]
    Unknown,
}

impl AppendedArity {
    /// The minimum number of appended args (0 when [`Unknown`](Self::Unknown)).
    #[must_use]
    pub const fn min(self) -> u8 {
        match self {
            Self::Exactly(n) | Self::AtLeast(n) => n,
            Self::OneOf(set) => set.counts()[0],
            Self::Unknown => 0,
        }
    }

    /// The maximum number of appended args, or `None` when unbounded /
    /// unknown.
    #[must_use]
    pub const fn max(self) -> Option<u8> {
        match self {
            Self::Exactly(n) => Some(n),
            Self::OneOf(set) => Some(set.counts()[set.counts().len() - 1]),
            Self::AtLeast(_) | Self::Unknown => None,
        }
    }

    /// Whether an arity check should run at all — `false` for
    /// [`Unknown`](Self::Unknown), whose count is indeterminate.
    #[must_use]
    pub const fn is_checkable(self) -> bool {
        !matches!(self, Self::Unknown)
    }

    /// Iterate the finite exact alternatives, if this descriptor has them.
    ///
    /// `AtLeast` is an open range and `Unknown` deliberately carries no
    /// checkable alternatives, so both return `None`.
    #[must_use]
    pub fn exact_counts(self) -> Option<impl Iterator<Item = u8>> {
        let (single, alternatives) = match self {
            Self::Exactly(count) => (Some(count), &[][..]),
            Self::OneOf(set) => (None, set.counts()),
            Self::AtLeast(_) | Self::Unknown => return None,
        };
        Some(single.into_iter().chain(alternatives.iter().copied()))
    }

    /// A registry-owned Tcl program showing what this arity shape lets the
    /// checker say about a callback: a fixed count it must accept, a set it
    /// must fit, a floor it is held to, or nothing at all.
    ///
    /// The match is exhaustive on purpose — `#[non_exhaustive]` binds only
    /// downstream crates, so a shape added here cannot compile until it has
    /// an example. These are flows rather than single words, so no carrier.
    #[must_use]
    pub const fn example(self) -> DocumentationExample {
        match self {
            Self::Exactly(_) => worked_example!(
                "proc byLength {a b} { expr {[string length $a] - [string length $b]} }\nlsort -command byLength {kiwi fig banana}";
                (0, "{a b}", "declares two parameters"),
                (1, "lsort -command", "appends two elements on every call, no more and no fewer"),
                (1, "byLength", "must accept that count or reports E002/E003"),
            ),
            Self::OneOf(_) => worked_example!(
                "proc greet {who} { puts \"hi $who\" }\nproc audit {args} { puts [llength $args] }\ntrace add execution greet {enter leave} audit\ngreet Ada";
                (1, "{args}", "accepts any count"),
                (2, "{enter leave}", "registers two operations that append different counts"),
                (2, "audit", "receives 2 words on enter and 4 on leave, so a fixed parameter list must fit both"),
                (3, "greet Ada", "fires both"),
            ),
            Self::AtLeast(_) => worked_example!(
                "set in [open a.bin r]\nset out [open b.bin w]\nproc done {count args} { puts \"copied $count\" }\nfcopy $in $out -command done";
                (2, "{count args}", "accepts one word plus an optional error message"),
                (3, "-command", "appends the count, plus an error message on failure: one argument is the floor, not the ceiling"),
                (3, "done", "is checked only against that lower bound"),
            ),
            Self::Unknown => worked_example!(
                "proc greet {who} { puts \"hi $who\" }\ninterp alias {} hello {} greet\nhello Ada";
                (1, "interp alias", "forwards hello to the target"),
                (1, "greet", "is referenced, so navigation reaches it, but its count is not checked"),
                (2, "hello Ada", "appends whatever the caller supplies, an indeterminate count"),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::{AppendedArity, AppendedAritySet, ArgRole};
    use crate::documentation::DocumentationExample;

    /// The source-alignment checks the Spec Studio applies to every worked
    /// example, run here at the source so a broken example fails in the crate
    /// that owns it: each arrow's needle must occur on its declared line, no
    /// label may be empty, and a declared carrier must be on its line too.
    fn alignment_errors(owner: &str, example: DocumentationExample) -> Vec<String> {
        let mut errors = Vec::new();
        let code = example.code;
        let lines: Vec<&str> = code.lines().collect();
        if example.annotations.len() < 2 {
            errors.push(format!("{owner} has too little flow"));
        }
        for annotation in example.annotations {
            let (line, needle) = (annotation.line, annotation.needle);
            if !lines.get(line).is_some_and(|text| text.contains(needle)) {
                errors.push(format!(
                    "{owner}: line {line} does not contain {needle:?} in {code:?}"
                ));
            }
            if annotation.label.is_empty() {
                errors.push(format!("{owner} has an empty arrow label"));
            }
        }
        if let Some(carrier) = example.carrier {
            let (line, needle) = (carrier.line, carrier.needle);
            if needle.is_empty() {
                errors.push(format!("{owner} has an empty carrier token"));
            } else if !lines.get(line).is_some_and(|text| text.contains(needle)) {
                errors.push(format!(
                    "{owner}: carrier line {line} does not contain {needle:?} in {code:?}"
                ));
            }
        }
        errors
    }

    #[test]
    fn every_arg_role_example_is_distinct_and_source_aligned() {
        let mut errors = Vec::new();
        let mut programs = HashSet::new();
        for &role in ArgRole::ALL {
            let example = role.example();
            if !programs.insert(example.code) {
                errors.push(format!("{role:?} reuses another role's worked example"));
            }
            errors.extend(alignment_errors(&format!("{role:?}"), example));
        }
        assert!(errors.is_empty(), "{}", errors.join("\n"));
    }

    /// One witness per shape. Coverage of the shapes themselves is the
    /// exhaustive `match` in `AppendedArity::example`, which a new variant
    /// breaks at compile time; this only checks what each witness says.
    #[test]
    fn every_appended_arity_example_is_distinct_and_source_aligned() {
        const SHAPES: [AppendedArity; 4] = [
            AppendedArity::Exactly(2),
            AppendedArity::OneOf(AppendedAritySet::from_sorted_unique(&[2, 4])),
            AppendedArity::AtLeast(1),
            AppendedArity::Unknown,
        ];
        let mut errors = Vec::new();
        let mut programs = HashSet::new();
        for shape in SHAPES {
            let example = shape.example();
            if !programs.insert(example.code) {
                errors.push(format!("{shape:?} reuses another shape's worked example"));
            }
            errors.extend(alignment_errors(&format!("{shape:?}"), example));
        }
        assert!(errors.is_empty(), "{}", errors.join("\n"));
    }

    #[test]
    fn finite_appended_arity_sets_preserve_non_contiguous_counts() {
        let arity = AppendedArity::OneOf(AppendedAritySet::from_sorted_unique(&[2, 4]));
        assert_eq!(arity.min(), 2);
        assert_eq!(arity.max(), Some(4));
        assert_eq!(
            arity.exact_counts().unwrap().collect::<Vec<_>>(),
            vec![2, 4]
        );
    }

    /// `braced_word_evaluated_in_frame` is the one answer to "does the callee
    /// substitute this brace-quoted word against the *caller's* variables?".
    /// Only the two roles that re-evaluate their word as caller-frame code say
    /// yes; every other role consumes the word as data, defers it, or runs it
    /// in a fresh frame.
    ///
    /// tclsh-proof: tclsh8.6.14 — `puts {$y}` prints `$y` with `y` undefined,
    /// while `expr {$y}` errors with `can't read "y": no such variable`.
    #[test]
    fn braced_word_evaluated_in_frame_is_body_and_expr_only() {
        let evaluated: Vec<ArgRole> = ArgRole::ALL
            .iter()
            .copied()
            .filter(|r| r.braced_word_evaluated_in_frame())
            .collect();
        assert_eq!(evaluated, vec![ArgRole::Body, ArgRole::Expr]);
    }

    /// A lambda literal carries code, but in a **fresh** frame, so it must not
    /// claim a read of the caller's variables.
    /// tclsh-proof: tclsh8.6.14 — `set x 7; apply {{} {puts $x}}` errors with
    /// `can't read "x": no such variable`.
    #[test]
    fn lambda_literal_is_script_bearing_but_not_caller_frame() {
        assert!(ArgRole::LambdaLiteral.carries_script());
        assert!(!ArgRole::LambdaLiteral.braced_word_evaluated_in_frame());
    }
}
