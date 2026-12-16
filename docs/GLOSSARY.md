# Compiler Glossary

Terms used throughout the Tcl LSP compiler documentation, ordered by
pipeline phase.  See also the [example walkthroughs](design/compiler/example-walkthroughs.md)
for worked examples of each concept.

---

## Full pipeline

```mermaid
flowchart LR
    SRC["Source text"] --> LEX["1. Lexer<br/>Token stream"]
    LEX --> SEG["2. Segmenter<br/>SegmentedCommand"]
    SEG --> IR["3. IR Lowering<br/>Module"]
    IR --> CFG["4. CFG<br/>CfgModule"]
    CFG --> SSA["5. SSA<br/>SsaFunction"]
    SSA --> ANA["6. Core Analyses<br/>FunctionUnit"]
    ANA --> SP["7. Specialised Passes"]
    SP --> CG["8. Codegen<br/>FunctionAsm"]

    SP --- OPT["Optimiser<br/>O100–O130"]
    SP --- TAINT["Taint<br/>T100–T106"]
    SP --- SHIM["Shimmer<br/>S100–S103, S110"]
    SP --- INTERP["Interprocedural<br/>ProcSummary"]
```

---

## Alphabetic index

[Admissibility](#admissibility) · [Artefact identity manifest and runtime context](#artefact-identity-manifest-and-runtime-context) · [AST](#ast) · [Barrier](#barrier) · [Basic block](#basic-block) · [C extension shim](#c-extension-shim) · [Call-site evidence](#call-site-evidence) · [Cell write](#cell-write) · [CFG](#cfg) · [Clause grammar](#clause-grammar) · [Codegen](#codegen) · [Codegen optimisation pass](#codegen-optimisation-pass) · [Command walk](#command-walk) · [CommandSpec](#commandspec) · [Compilation unit](#compilation-unit) · [Compiled artefact](#compiled-artefact) · [Completion path](#completion-path) · [Concrete syntax tree (CST) / red-green tree](#concrete-syntax-tree-cst--red-green-tree) · [Configuration authority](#configuration-authority) · [Constant folding](#constant-folding) · [CSE](#cse) · [Data-flow graph](#data-flow-graph) · [DCE](#dce) · [Def-use chains](#def-use-chains) · [Dependency tier and codegen capability](#dependency-tier-and-codegen-capability) · [Diagnostic policy](#diagnostic-policy) · [Diagnostic report](#diagnostic-report) · [dialect](#dialect) · [Dispatch-stability proof](#dispatch-stability-proof) · [Dominance frontier](#dominance-frontier) · [Dominator / idom](#dominator--idom) · [environment](#environment) · [Edge refinement](#edge-refinement) · [Escape tag](#escape-tag) · [Evaluator generation](#evaluator-generation) · [Evaluator route](#evaluator-route) · [Estate journal](#estate-journal) · [Existence](#existence) · [Finding](#finding) · [FormSpec](#formspec) · [Frame-only var](#frame-only-var) · [GVN](#gvn) · [Guard identity](#guard-identity) · [ICIP](#icip) · [iControl REST transaction](#icontrol-rest-transaction) · [iRule timing counters](#irule-timing-counters) · [InstCombine](#instcombine) · [Interpreter domain](#interpreter-domain) · [IPA](#ipa) · [IR](#ir) · [Keyed update](#keyed-update) · [Lattice](#lattice) · [LCP](#lcp) · [Lexing](#lexing) · [LICM](#licm) · [Lifecycle (registry)](#lifecycle-registry) · [Liveness](#liveness) · [Load tree](#load-tree) · [Lowering](#lowering) · [LVT](#lvt) · [Member effect](#member-effect) · [Memory-SSA](#memory-ssa) · [Native proc entry](#native-proc-entry) · [Object handle](#object-handle) · [ObjectClassSpec](#objectclassspec) · [package](#package) · [Option effect](#option-effect) · [Pattern recognition](#pattern-recognition) · [Phi node (φ)](#phi-node-φ) · [Rendered-value properties](#rendered-value-properties) · [Requirement straddle](#requirement-straddle) · [Runtime backing](#runtime-backing) · [salsa](#salsa) · [SCCP](#sccp) · [Shimmer](#shimmer) · [Side-effects](#side-effects) · [Site claim and pack fact stamp](#site-claim-and-pack-fact-stamp) · [Source edge](#source-edge) · [Special variable](#special-variable) · [SSA](#ssa) · [SSA value key](#ssa-value-key) · [Strength reduction](#strength-reduction) · [SubCommand](#subcommand) · [Symbol-definer command](#symbol-definer-command) · [Tail position](#tail-position) · [Tail-call optimisation](#tail-call-optimisation) · [Taint analysis](#taint-analysis) · [Taint colour](#taint-colour) · [Taint sink](#taint-sink) · [Taint source](#taint-source) · [Template word](#template-word) · [Trace](#trace) · [Transfer summary](#transfer-summary) · [Type inference](#type-inference) · [Unit linkage](#unit-linkage) · [Unused procs elimination](#unused-procs-elimination) · [Value provenance](#value-provenance) · [Value transfer](#value-transfer) · [ValueOps](#valueops) · [Var-escape analysis](#var-escape-analysis) · [Version floor](#version-floor) · [VEX](#vex) · [Workspace index](#workspace-index) · [World-state contents lattice](#world-state-contents-lattice)

---

## Phase 1 — Parsing

### Lexing

The first pass of the compiler. Turns source text into a stream of
tokens with exact source ranges, handling Tcl's substitution rules
(word expansion, braces, brackets, quotes, backslash escapes). The
lexer is also responsible for preserving the whitespace and range
information every later pass relies on to point diagnostics at the
right character. Implemented by `Lexer` in `tcl_lexer::lexer`.

```mermaid
flowchart LR
    SRC["set x $y"] --> L["Lexer"]
    L --> T1["Esc 'set'"]
    L --> T2["Sep"]
    L --> T3["Esc 'x'"]
    L --> T4["Sep"]
    L --> T5["Var 'y'"]

    style L fill:#e1f5fe
```

> Every token carries a start and end offset; ranges are the single
> source of truth used by diagnostics, hover, and code actions.

See also: [Lexing and segmentation](design/compiler/lexing-segmentation.md).
KCS tag: `lexing`.

### AST

Abstract Syntax Tree — a tree representation of parsed source code
structure.  In this compiler, expression bodies (`expr {…}`) are parsed
into `ExprNode` AST trees (`tcl_syntax::expr::ast`).

```mermaid
graph TD
    ADD["ExprNode::Binary<br/>op: Add"] --> VAR_A["ExprNode::Var<br/>$a"]
    ADD --> MUL["ExprNode::Binary<br/>op: Mul"]
    MUL --> VAR_B["ExprNode::Var<br/>$b"]
    MUL --> LIT["ExprNode::Literal<br/>2"]
```

> Example: `expr {$a + $b * 2}` — the AST respects operator precedence
> (`*` binds tighter than `+`).

See also: [Expression parsing](design/compiler/expression-parsing.md).
KCS tag: `lexing`.

### dialect

The name a user gives the language a file is written in — the value every
`tclLsp.dialect` setting, `# tcl-dialect:` directive, `--dialect` flag and
editor language id carries. Each name resolves through one seam
(`tcl_registry::model::ingress::resolve_environment`) to an
[environment](#environment). The selectable set
(`EnvironmentRegistry::selectable`) has two kinds: *languages* —
`tcl8.4`, `tcl8.5`, `tcl8.6`, `tcl9.0`, `tcl9.1`, `f5-irules`, `f5-iapps`,
`f5-tmsh`, `f5-bigip`, `jim`, `bpf`, `expect`, `spectcl`, `sslictcl` — and
*Tcl + packages* — `tk` and the six EDA tool shells `cadence-eda-tcl`,
`intel-quartus-eda-tcl`, `mentor-eda-tcl`, `microchip-libero-eda-tcl`,
`synopsys-eda-tcl`, `xilinx-eda-tcl`. Every list a user sees is read from
that set at runtime or generated from it
([docs/generated/environments.md](generated/environments.md)). Internally,
`DialectProfile` is the lexer's and the editors' identity key, never a
user-facing list. The name is threaded from the workspace's language id all
the way through the pipeline. On the lexer side,
`LexerConfig::for_dialect` (`tcl_lexer::lexer`) turns a dialect name
into the right flags — for example `tcl8.4` disables `{*}` word
expansion and `f5-irules` enables the iRules brace separator, while an
unknown name falls back to the Tcl-8.5+ defaults so a typo never
silently changes parsing. On the registry side, each command's
availability is stated as a `&[SpecSurface]` — rows saying which provider
offers it over which release windows (`tcl_dialect::model`) — and answered
against the document's point; `surface: None` on a `CommandSpec` means the
command is available everywhere.

See also: [Command registry](design/compiler/command-registry.md),
[Environment selection](design/contracts/environment-selection.md).
KCS tag: `lexing`.

---

### environment

The named, selectable definition a dialect name resolves to
(`tcl_dialect::model::EnvironmentDefinition`, held in the
`EnvironmentRegistry`): a core family at a release — or a whole release
ladder, as `jim` — the [packages](#package) it places ambient or hosted, its
aliases, an editor language identity drawn from the fixed contributed set
(`tcl-irule`, `tcl-jim`, `tcl-xilinx`, …), its detection facts (file
extensions, file names, shebang words), and a `kind`: `Language` (the
language itself is the identity) or `Packages` (a stock Tcl release plus
libraries — `tk` and the EDA tool shells). Kind drives picker grouping, the
generated description (`Xilinx Vivado — Tcl 8.5 + vivado, sdc, upf`) and the
one-time server notice, never resolution or grammar. `tk`, `jim` and every
pack-declared shell are environments with no `DialectProfile` row; the
lenient `tcl` sink is an environment that is never listed.

See also: [Environment selection](design/contracts/environment-selection.md),
[Dialect and package registry](design/registry/dialect-and-package-registry-redesign.md).
KCS tag: `lexing`.

---

### package

A provider of versioned command-surface declarations layered on a core
family: Tk, a tcllib module, Expect's commands, the F5 iApps and tmsh
surfaces, an EDA vendor library (`vivado`, `sdc`, `upf`, …). A command
gated by `required_package` resolves only where its package is present; a
*closed-world* package — placed ambient somewhere and hosted nowhere —
resolves only in the [environment](#environment) that ships it, so a Vivado
command never answers under plain Tcl or a rival shell. An EDA tool is a set
of packages on a Tcl release, not a dialect of its own.

See also: [EDA tools as library packages](design/registry/eda-library-packages.md),
[Spec packs](design/registry/spec-packs.md).
KCS tag: `lexing`.

### Load tree

Every file the analysis of one document reads, as a graph: the document,
then each file a `source`, `package require`, `auto_load`, `namespace
import`, or `load` reaches, and each file the workspace scan found a called
command in, each recorded the first time it is reached. Every edge records
its call site, the word as written, and whether the target was read, was
already loaded (a repeat or a cycle), or could not be resolved, and why. An
issue report carries it, and `tcl report --replay` rebuilds a workspace from
it.

See also: [Issue report contract](design/contracts/issue-report.md),
[package](#package).

---

## Phase 2 — Segmentation and error recovery

No new terms — this phase produces `SegmentedCommand` objects and *ghost*
byte injections (see [Example 20](design/compiler/example-walkthroughs.md#example-20-error-recovery--unclosed-bracket)).
There is no distinct token type for an injected delimiter: `segment_with_recovery()`
(`rust/tcl-compiler/src/segmenter.rs`) accumulates a `ghosts: BTreeMap<u32, u8>`
mapping a source offset to the byte inserted there, and re-lexes through
`build_document_with_ghosts`.

```mermaid
flowchart LR
    SRC["Malformed source"] --> P1["First parse"]
    P1 -->|"unclosed delimiter"| HEUR["Heuristic match"]
    HEUR --> VT["ghost byte injection"]
    VT --> P2["Second parse"]
    P2 --> CLEAN["Clean SegmentedCommand list"]
    P2 --> DIAG["E201–E206 diagnostics"]
```

### Command walk

The registry-driven analyser traversal that visits each segmented command
before IR lowering. It combines the lexer's `args` and `arg_tokens` with the
resolved `CommandSpec`, including command forms, options, subcommands,
dialect availability, and argument roles. Command-validity, security,
version, iRules-event, Tk, and scope diagnostics originate here; they do not
require a typed IR statement. Implemented across `tcl_compiler::analyser`.

KCS tag: `command-walk`.

### Concrete syntax tree (CST) / red-green tree

The lossless, position-independent syntax tree the segmenter builds, and the
representation the formatter, minifier, AOT lowering, and per-command tooling
read from. It follows the Roslyn / rust-analyzer **red-green** split: the
*green* tree stores only *widths* and children, with structurally identical
subtrees comparing equal by value. Children are inline, so the current CST
does not pointer-share subtrees or provide cross-edit reuse; a *red* overlay
resolves absolute positions lazily, reproducing the exact `Token` offsets the
lexer emits. **Trivia** (whitespace, end-of-line, comments) is *attached* to the
adjacent token rather than living as sibling tokens, so a command is pure
syntax while every byte still round-trips. `SegmentedCommand`s are derived from
it byte-identically. Implemented in `tcl_compiler::parsing::syntax`.

See also: [The canonical concrete syntax tree](design/compiler/syntax-tree.md).
KCS tag: `lexing`.

---

## Phase 3 — IR lowering

### Lowering

The pass that turns the tokenised command stream into typed IR
statements. Every command known to the registry maps to one or more
`Statement` nodes via an `arg_roles` table that says which tokens
are expressions, bodies, variable names, or literal arguments. The
lowering dispatch is what lets the analyser treat `if`, `while`,
`proc`, and user-defined commands uniformly downstream. Implemented
in `tcl_compiler::lowering`.

```mermaid
flowchart LR
    TOKENS["set x [expr {$a + 1}]"] --> LOW["lowering<br/>dispatch"]
    LOW --> IR["IRAssign<br/>target=x<br/>value=IRExpr($a + 1)"]

    style LOW fill:#e1f5fe
    style IR fill:#e8f5e9
```

> Lowering is where a token stream stops being a list of words and
> starts being a program the analyser can reason about.

See also: [IR types and lowering](design/compiler/ir-types-lowering.md)
and [Lowering dispatch](design/compiler/lowering-dispatch.md).
KCS tag: `lowering`.

### IR

Intermediate Representation — a structured, typed representation of Tcl
commands between parsing and code generation.  Defined in
`tcl_compiler::ir`; the `Statement` enum covers every statement kind,
and each variant carries the source `Span` diagnostics point at.

```mermaid
classDiagram
    class Statement {
        <<enum>>
    }
    class AssignConst {
        +name: String
        +value: String
    }
    class AssignExpr {
        +name: String
        +expr: ExprNode
    }
    class Call {
        +command: String
        +args: Vec~String~
        +defs: Vec~String~
    }
    class Barrier {
        +command: String
        +reason: String
    }
    class If {
        +clauses: Vec~IfClause~
        +else_body: Option~Script~
    }
    Statement <|-- AssignConst
    Statement <|-- AssignExpr
    Statement <|-- AssignValue
    Statement <|-- Incr
    Statement <|-- ExprEval
    Statement <|-- Call
    Statement <|-- Return
    Statement <|-- Barrier
    Statement <|-- Block
    Statement <|-- UpFrame
    Statement <|-- If
    Statement <|-- For
    Statement <|-- While
    Statement <|-- Foreach
    Statement <|-- Catch
    Statement <|-- Try
    Statement <|-- Switch
```

See also: [IR types and lowering](design/compiler/ir-types-lowering.md).
KCS tag: `lowering`.

### Barrier

The IR statement that stands in for a command whose runtime effects
defeat static analysis. `eval`, `uplevel`, and `upvar` can name and
rewrite arbitrary variables, and a control-flow command whose body or
option words are not literal — `if` with a non-literal body, `switch`
with a computed arm list, `catch` with a dynamic body — cannot be
lowered to structured IR at all. Lowering emits a barrier in their
place, carrying the original command name, its argument texts, and a
human-readable reason. SCCP widens the values it is tracking to
`Overdefined` at a barrier, and load forwarding (`O102`) refuses to
carry a literal past one, because the command could have reassigned
the name in between. Defined as `Statement::Barrier` in
`tcl_compiler::ir`.

See also: [IR types and lowering](design/compiler/ir-types-lowering.md).
KCS tag: `lowering`.

### CommandSpec

The central metadata type for a Tcl command — describes its argument
layout, purity, side effects, taint properties, event validity, and
dialect membership.  See `CommandSpec` in `tcl_registry::spec`.

```mermaid
flowchart TD
    CS["CommandSpec"] --> FS["FormSpec[]<br/>getter / setter"]
    CS --> SC["SubCommand{}<br/>ensemble operations"]
    CS --> TH["TaintHint<br/>sources & sinks"]
    CS --> AR["ArgRole{}<br/>argument semantics"]
    CS --> VS["ValidationSpec<br/>arity constraints"]
    SC --> FS2["FormSpec[]<br/>per-subcommand"]
    SC --> TT["TaintTransform<br/>colour hooks"]
    SC --> CG["CodegenHook<br/>specialised bytecode"]
```

See also: [Command registry](design/compiler/command-registry.md)
and [Command registry event model](design/contracts/command-registry-event-model.md).

### SubCommand

An ensemble operation selected by the first argument (e.g.
`string length`, `HTTP::header value`).  Each has its own arity, purity,
return type, and taint transform hooks.  See `SubCommand` in
`tcl_registry::spec`.

See also: [Command registry](design/compiler/command-registry.md).

### FormSpec

An invocation form of a command — getter (reads state) or setter (writes
state), each with its own arity and side-effect classification.  See
`FormSpec` in `tcl_registry::hover`.

See also: [Command registry](design/compiler/command-registry.md).

### Clause grammar

The registry descriptor for the word grammar of a clause chain — `if` /
`elseif` / `else`, `try` / `on` / `trap` / `finally`, `for`, `while`, the
`foreach` family, `catch` — naming each clause's keyword, its slots and
their argument roles, when its body runs, its lifecycle, and how many
clauses one call selects. It gives locations and grammar and nothing
executable: first-match dispatch, list iteration, and completion belong to
the [value-transfer](#value-transfer) interface's structural plan, declared
beside it and never inferred from the slots. Built as
`ClauseGrammarSpec` on `CommandSpec` (and `SubCommand`, for `dict for` and
its siblings), read through one derived `clause_plan` query so no consumer
outside the registry walks clause keywords itself;
`CommandSpec::clause_shape_check` remains only as the escape hatch for a
chain no grammar can spell. See `ClauseGrammarSpec` in
`tcl_registry::clause_grammar`.

See also: [Registry consumer contracts § The clause-grammar descriptor](design/compiler/registry-consumer-contracts.md#the-clause-grammar-descriptor),
[How do I find where a clause shape comes from?](kcs/compiler/kcs-qa-where-does-a-clause-shape-come-from.md).

### Option effect

The declaration on an option row of what the option's presence does to
the call: it disables or selects a value on a closed axis (substitution
kind, pattern language, case sensitivity, selection mode), suppresses a
role the command's own layout would otherwise assign, changes how many
trailing words the option scan reserves, or ends option parsing. Options
over one axis share a family whose base says whether a selection also
turns the other values off, and one derived `option_effects` query
answers for a resolved call, in place of the two native resolvers that
used to read a command's own option table by name. Built as
`OptionEffect` on `OptionSpec`; `subst`'s two substitution families and
`lsearch`'s pattern-language family are its two shipped families. See
`OptionEffect` in `tcl_registry::option_effect`.

See also: [Registry consumer contracts § Options with semantic effects](design/compiler/registry-consumer-contracts.md#options-with-semantic-effects),
[How do I declare an option effect in a `.tclspec` pack?](kcs/kcs-howto-declare-an-option-effect-in-a-tclspec-pack.md).

### Lifecycle (registry)

The `introduced` / `deprecated` / `retired` triple every gateable registry
entity carries — a command, subcommand, second-level subcommand, option,
option constraint, side effect, form, or literal argument value — on
either its owning package's version axis or the core Tcl axis.
`introduced` is the first release an entity exists in; `retired` is the
first release it no longer exists in, an **exclusive** bound (`retired:
10.0.0` means 10.0.0 is the first release without it, not the last one
with it); `deprecated` marks it on notice while still available. A
retired entity is never also reported deprecated. A child's lifecycle
must stay inside its declaring parent's window — checked by
`Lifecycle::intersect` — which the registry sweep enforces as a hard gate
for every compiled-in spec. See `Lifecycle` in `tcl_registry::lifecycle`.

See also: [SpecTcl pack design](design/registry/spec-packs.md#version-ranges-introduced-deprecated-retired),
[W135](kcs/codes/kcs-diagnostic-w135-command-needs-newer-package.md),
[W139](kcs/codes/kcs-diagnostic-w139-retired-at-resolved-version.md),
[W144](kcs/codes/kcs-diagnostic-w144-deprecated-at-resolved-version.md).

### Version floor

The resolved minimum version of a package (or, on the Tcl-core axis, of
Tcl itself) a source file is checked against when deciding whether a
[lifecycle](#lifecycle-registry)-gated entity is available. The floor
comes from the active dialect profile's library pin, raised by the
highest guaranteed lower bound among the file's unconditional, unguarded
`package require <pkg> <req>` lines — a require inside a branch that may
not run (an `if` body, a `catch`, a `try` body or handler) does not count,
because it does not guarantee the version on every path; a `try`
`finally` script does, because it always runs. An explicit require can
only *raise* the floor, never lower what the profile already ships. See
`Analyser::package_version_floor` in
`tcl_compiler::analyser::diagnostics::version_gate`.

See also: [W135](kcs/codes/kcs-diagnostic-w135-command-needs-newer-package.md).

### Requirement straddle

The case where a `package require Foo A-B` version **range** admits more
than the [version floor](#version-floor) alone guarantees: the floor
check asks only about `A`, but the loaded package could really be
anywhere in `[A, B)`, so a range whose stated upper bound `B` reaches past
an entity's retiring release leaves that entity missing from part of the
accepted window even though the floor is satisfied. Only a **stated**
upper bound participates — a bare `A` or an open `A-` states no ceiling
and cannot straddle anything. The straddling case reports the ordinary
`W139` with a hedged message ("not available in every version satisfying
requirement …") rather than the plain retirement wording, because the
entity genuinely is available at the low end of the range. See
`Analyser::requirement_straddle_diagnostic` in
`tcl_compiler::analyser::diagnostics::version_gate`, and
`tcl_registry::version::requirement_upper_bound`.

See also: [W139](kcs/codes/kcs-diagnostic-w139-retired-at-resolved-version.md).

### ObjectClassSpec

Registry metadata for a `TclOO` / megawidget class whose instances are
dispatched as `$obj <method> …`.  Attached to the class factory command and
carrying the class's instance methods (each a `SubCommand`), so an object
handle's method options resolve through the registry.  See `ObjectClassSpec`
in `tcl_registry::spec`.

See also: [Command registry](design/compiler/command-registry.md).

### Member effect

The declaration of what one member word of a definition body does: a
callable member with its receiver side, its lifecycle role, and its name,
parameter, and body slots; a dispatch redirect; a state declaration with
its scope; a contribution to an ancestry or interposition slot; a
visibility change; or a retraction. The vocabulary is closed and
family-neutral — no variant names `TclOO`, snit, or itcl — and
`MemberKind` stays the layout fact beside it. Built as
`MemberEffect` on `MemberSpec`, read through one derived `DefinitionBodyGrammar::member_row`
query that the class hierarchy, method arity, and `my` dispatch all fold
over generically instead of each hand-matching member keywords. See
`MemberEffect` in `tcl_registry::definer`.

See also: [Registry consumer contracts § The member-effect descriptor](design/compiler/registry-consumer-contracts.md#the-member-effect-descriptor),
[ObjectClassSpec](#objectclassspec),
[How do I find what a member effect says?](kcs/compiler/kcs-qa-what-does-a-member-effect-say.md).

### Symbol-definer command

A command whose registry `CommandSpec` carries a `defines_symbol` (`SymbolDef`)
descriptor, declaring that one of its arguments binds a navigable definition
*name* the editor outline should list — the tcltest definers `test NAME …`
(test case), `testConstraint NAME value` (constraint), and `customMatch MODE
command` (match mode).  The descriptor gives the name argument index, an
optional description argument, an optional `requires_arg` (record only when that
argument is present, so a setter defines but a same-named getter does not), and
the outline category (`DefinedSymbolKind` — `Test` / `Constraint` / `Matcher`).
Every symbol consumer (document + workspace symbols) discovers the definition
generically from the registry, so the name is resolved through the analyser's
constant-propagation lattice and recorded without any command-name check.  See
`SymbolDef` in `tcl_registry::symbol_def`.

See also: [Command registry](design/compiler/command-registry.md).

### Object handle

A command name that names a `TclOO` object instance (returned by
`Class new` / bound by `Class create name`), invoked as `$handle method …`.
The [object-handle tracking](design/compiler/command-registry.md) harvests
`set var [Class new]` provenance so `$var` is known to hold an instance of a
registry-modelled class.

---

## Phase 4 — CFG construction

### Basic block

A straight-line sequence of IR statements with no branches except at the
end.  Represented by `Block` in `tcl_compiler::cfg`.

See also: [CFG construction](design/compiler/cfg-construction.md).
KCS tag: `cfg`.

### CFG

Control Flow Graph — a directed graph of basic blocks connected by jumps
and branches.  Built by `build_cfg()` in `tcl_compiler::cfg_builder`
(producing a `CfgModule`).

```mermaid
flowchart TD
    E["entry_1<br/>x = 1<br/>branch($x < 0)"]
    E -->|true| THEN["if_then_3<br/>sign = -1"]
    E -->|false| NEXT["if_next_4<br/>branch($x > 0)"]
    NEXT -->|true| THEN2["if_then_5<br/>sign = 1"]
    NEXT -->|false| ELSE["if_next_6<br/>sign = 0"]
    THEN --> END["if_end_2<br/>φ(sign₁,sign₂,sign₃)"]
    THEN2 --> END
    ELSE --> END
    END --> EXIT["exit"]

    style E fill:#e1f5fe
    style END fill:#fff3e0
```

> Example: `if/elseif/else` chain from Example 7.

```mermaid
flowchart TD
    E2["entry<br/>i = 0"] --> H["while_header<br/>branch(i < 5)"]
    H -->|true| B["while_body<br/>incr i"]
    H -->|false| END2["while_end"]
    B --> H

    style H fill:#e8f5e9
    style B fill:#e8f5e9
```

> Example: `while` loop with back-edge from body to header.

See also: [CFG construction](design/compiler/cfg-construction.md)
and [Control flow patterns](design/compiler/control-flow-patterns.md).
KCS tag: `cfg`.

---

## Phase 5 — SSA construction

### SSA

Static Single Assignment — a form where every variable is defined exactly
once.  Multiple definitions of the same source variable get unique
*version numbers* (e.g. `x₁`, `x₂`).  Built by `build_ssa()` in
`tcl_compiler::ssa` (producing a `SsaFunction`).

```mermaid
flowchart TD
    E["entry_1<br/>x₁ = 1"]
    E -->|true| T["if_then_3<br/>y₁ = 10"]
    E -->|false| F["if_next_4"]
    T --> M["if_end_2"]
    F --> M

    style E fill:#e1f5fe
    style M fill:#fff3e0
```

> Unique version per definition: `x₁` in entry, `y₁` in then-branch.

See also: [SSA construction](design/compiler/ssa-construction.md)
and [CFG/SSA fact model](design/compiler/cfg-ssa-fact-model.md).
KCS tag: `ssa`.

### SSA value key

A `(variable_name, version)` tuple that uniquely identifies one
definition of a variable.  Type alias `SsaValueKey` in
`tcl_compiler::def_use`.

See also: [SSA construction](design/compiler/ssa-construction.md).
KCS tag: `ssa`.

### Phi node (φ)

An SSA construct placed at control flow merge points.  `φ(x₁, x₃)` means
"use `x₁` if control arrived from predecessor 1, or `x₃` if from
predecessor 2."  Represented by `Phi` in `tcl_compiler::ssa`.

```mermaid
flowchart TD
    A["Block A<br/>x₁ = 5"] --> M["Merge block<br/>x₃ = φ(x₁, x₂)"]
    B["Block B<br/>x₂ = 10"] --> M

    style M fill:#fff3e0
```

> The phi node selects `x₁` or `x₂` based on which predecessor executed.

```mermaid
flowchart TD
    INIT["entry<br/>i₁ = 0"] --> HEAD["header<br/>i₂ = φ(i₁, i₃)<br/>branch(i₂ < 5)"]
    HEAD -->|true| BODY["body<br/>i₃ = i₂ + 1"]
    BODY --> HEAD
    HEAD -->|false| EXIT["exit"]

    style HEAD fill:#e8f5e9
```

> Loop phi: merges the initial value (`i₁ = 0`) with the loop-carried
> update (`i₃`).

See also: [SSA construction](design/compiler/ssa-construction.md).
KCS tag: `ssa`.

### Dominator / idom

Block A *dominates* block B if every path from the entry to B passes
through A.  The *immediate dominator* (`idom`) is the closest dominator.
Stored in `SsaFunction.idom` (`tcl_compiler::ssa`).

```mermaid
flowchart TD
    E["entry (root)"] --> T["if_then"]
    E --> F["if_next"]
    E --> M["if_end"]
    M --> X["exit"]

    style E fill:#e1f5fe
```

> Dominator tree for an `if/else`: entry dominates all blocks.
> `if_end` dominates `exit`.

See also: [SSA construction](design/compiler/ssa-construction.md).
KCS tag: `ssa`.

### Dominance frontier

The set of blocks where a variable's dominance "ends" — these are where
phi nodes must be inserted.  Stored in
`SsaFunction.dominance_frontier` (`tcl_compiler::ssa`).

```mermaid
flowchart TD
    E["entry"] --> T["if_then<br/>x₂ = 10"]
    E --> F["if_next"]
    T --> M["if_end ← DF(if_then)"]
    F --> M

    style M fill:#ffecb3
```

> `if_end` is in the dominance frontier of `if_then` for variable `x` —
> a phi node is placed here.

See also: [SSA construction](design/compiler/ssa-construction.md).
KCS tag: `ssa`.

---

## Phase 6 — Core analyses

### SCCP

Sparse Conditional Constant Propagation — a combined constant propagation
and unreachable-code analysis that runs over the SSA graph.  Implemented
by `sccp()` in `tcl_compiler::sccp`.

See also: [SCCP and core analyses](design/compiler/sccp-core-analyses.md).
KCS tag: `sccp`.

### Lattice

A mathematical structure used in dataflow analysis where values flow from
*bottom* (unknown) toward *top* (overdefined).  The SCCP value lattice is
`LatticeValue` (`tcl_compiler::analyses`); the type lattice is
`TypeLattice` (`tcl_compiler::types`).

```mermaid
flowchart BT
    UNK["UNKNOWN<br/>(bottom — not yet analysed)"]
    CONST["CONST(value)<br/>(provably constant)"]
    OVER["OVERDEFINED<br/>(top — multiple values)"]
    UNK --> CONST --> OVER

    style UNK fill:#e8f5e9
    style CONST fill:#e1f5fe
    style OVER fill:#ffcdd2
```

> SCCP value lattice.  Values flow upward — once a value reaches
> OVERDEFINED it never goes back.

```mermaid
flowchart BT
    U2["UNKNOWN"]
    K["KNOWN(TclType)"]
    S["SHIMMERED(from → to)"]
    O2["OVERDEFINED"]
    U2 --> K --> S --> O2

    style U2 fill:#e8f5e9
    style K fill:#e1f5fe
    style S fill:#fff3e0
    style O2 fill:#ffcdd2
```

> Type lattice.  SHIMMERED records forced type coercion.

See also: [SCCP and core analyses](design/compiler/sccp-core-analyses.md)
and [Constant folding and type inference](design/compiler/constant-folding-type-inference.md).
KCS tag: `sccp`.

### Liveness

A dataflow analysis that determines which SSA values are "live" (may
still be read) at each program point.  Liveness is computed where a
consumer needs it rather than stashed on a per-function aggregate:
`live_out_by_name()` (`rust/tcl-compiler/src/slot_allocation.rs`) for slot
interference, and `liveness_dead_stores()`
(`rust/tcl-compiler/src/dead_stores.rs`) for the `DeadStore` list, both
reading the `FunctionUnit` that `CompilationUnit::build_for()` builds.

```mermaid
flowchart LR
    DEF["x₁ = 42<br/>(definition)"] --> LIVE["live region<br/>x₁ may be read"]
    LIVE --> USE["puts $x<br/>(last use)"]
    USE --> DEAD["x₁ is dead"]

    style LIVE fill:#e8f5e9
    style DEAD fill:#ffcdd2
```

> A value is live from its definition until its last use.  After that,
> it is dead and can be eliminated.

See also: [SCCP and core analyses](design/compiler/sccp-core-analyses.md).
KCS tag: `liveness`.

### Shimmer

Tcl's internal type coercion: when a value's string representation is
reinterpreted as a different type (e.g. `"42"` read as an integer).
Recorded by the `Shimmered` kind of `TypeLattice` (`tcl_compiler::types`).

```mermaid
flowchart LR
    STR["&quot;42&quot;<br/>STRING intrep"] -->|"expr {$x + 1}"| INT["42<br/>INT intrep"]
    INT -->|"string length $x"| STR2["&quot;42&quot;<br/>STRING intrep"]

    style STR fill:#e1f5fe
    style INT fill:#fff3e0
    style STR2 fill:#ffcdd2
```

> Each arrow is a shimmer — Tcl silently converts the internal
> representation.  Excessive shimmering degrades performance.

Most shimmers are a performance concern (`S100`/`S101`/`S102`, plus the
shared-value copy-on-write cost `S103` — mutating a value another live
variable still holds makes Tcl duplicate it first).  One shimmer is
a **correctness** concern: a byte array (binary data) forced through
character-string semantics and written back as bytes re-encodes every byte
`≥ 0x80` (latin-1 decode → UTF-8 encode), corrupting the data.  This is
reported as `S110` — the iRules `*::payload` rewrite bug and the plain-Tcl
`binary format` → `string …` → `binary scan` round-trip.  See
[`kcs-feature-byte-array-corruption.md`](kcs/features/kcs-feature-byte-array-corruption.md).

See also: [Shimmer reference behaviour](design/contracts/shimmer-reference-behaviour.md).
KCS tag: `shimmer`.

### Type inference

Flow-sensitive inference of a Tcl value's type over the SSA graph.
The type lattice has `UNKNOWN`, `KNOWN(TclType)`, `SHIMMERED(from → to)`,
and `OVERDEFINED` states; join points use lattice meet and record a
shimmer when two different known types meet.  Implemented in
`tcl_compiler::types` and driven from `tcl_compiler::analyses`.

See also: [SCCP and core analyses](design/compiler/sccp-core-analyses.md)
and [Constant folding and type inference](design/compiler/constant-folding-type-inference.md).
KCS tag: `type-infer`.

### Value transfer

The registry-owned answer for one command invocation on the value
axis: the command's result, the ordered outcome for each storage place it
may affect — write a value, preserve the prior state, unbind, or may-write
with bounded facts — the semantic types of both, and the evidence the
answer depends on. The registry declares what an invocation computes and
which places it writes; the analyser owns the generic operations that
prove operands, resolve places, validate the answer, and join it into the
[SCCP](#sccp) lattice. A known result authorises propagation, never the
deletion of the producing operation. Computed through a declared evaluator
route (a shared core, the shared expression engine, or a declared
implementation in the bounded engine), never inferred from purity.
The routes are `EvalRoute::Direct`, `Expression`, and `Implementation`,
with `None` for a declared absence
(`rust/tcl-registry/src/value_transfer/route.rs`), and the outcomes write,
preserve, unbind, and may-write (`StoreOutcome` in
`rust/tcl-registry/src/value_transfer/answers.rs`). `incr`, `append`,
`lappend`, the [cell write](#cell-write) behind `set`, the
[keyed updates](#keyed-update) of `dict`, `string range`, `list`,
`llength`, and `string length` are among the commands the direct route
answers.

See also: [Value transfers](design/compiler/value-transfers.md), [Value evaluation](design/compiler/value-evaluation.md), [Worked examples](design/compiler/value-transfers-examples.md), [Value-transfer migration](design/compiler/value-transfers-migration.md), [Registry consumer contracts](design/compiler/registry-consumer-contracts.md), [Diagnostic policy](design/compiler/diagnostic-policy.md), and
[Constant folding](#constant-folding).

### Cell write

The [value transfer](#value-transfer) of `set`: `set name value` writes
the value, byte for byte, to the place the resolver gives the `VarWrite`
role and answers it as the result; `set name` answers the value the place
holds and writes nothing. An absent or unproven prior is never a value:
reading it is the program's error, so the route declines. In statement
position the solver transfers the typed assignment itself; the route
serves the invocation-shaped uses, `[set x]` first. `CellWriteSemantics`
in `tcl_registry::value_transfer::cell_write`.

See also: [Value transfers § Storage-writing commands](design/compiler/value-transfers.md#storage-writing-commands),
[Keyed update](#keyed-update).

### Keyed update

A [value transfer](#value-transfer) that rewrites one key path of the
dictionary a variable holds — `dict set`, `unset`, `incr`, `append`,
`lappend`, and their `::tcl::dict::` spellings, which share one
declaration because the dictionary is found by its `VarWrite` role. The
route reads the prior dictionary, rebuilds it through the shared dict
core, and writes it back: the new dictionary is both the result and the
one store. A malformed dictionary, a missing intermediate key of `dict
unset`, and a non-integer increment are the program's errors and decline;
an absent variable is the empty dictionary only once its absence is
proven. `KeyedUpdateSemantics` in
`tcl_registry::value_transfer::keyed_update`.

See also: [Value transfers § Storage-writing commands](design/compiler/value-transfers.md#storage-writing-commands),
[Cell write](#cell-write).

### Completion path

One way a [value transfer](#value-transfer) lets an invocation
complete: normally, with a completion code (`return`, `break`, `continue`,
a numeric `-code`), or with an error after a known prefix of its ordered
stores. Storage outcomes are indexed by completion path, and the prefix
rule fixes what an error edge leaves behind: the outcome says how many of
the ordered stores ran, and every target after that index is preserved.
`CompletionPath`, alongside the `CompletionProtocol` that says how a
body's completion becomes the command's
(`rust/tcl-registry/src/value_transfer/answers.rs`).

See also: [Value transfers § `catch`, `try`, and completion](design/compiler/value-transfers.md#catch-try-and-completion).

### Existence

The third lattice rung: a flow-sensitive bound/unbound fact per
storage place and per SSA version of its binding, with `Pending` as the
bottom, `Unbound`, `Bound` carrying the binding kind of a proven scalar or
array, and `MayBound` as the top. The solver owns it and storage outcomes
feed it — a write binds, a preserve leaves the fact alone, an unbind
clears it, a may-write joins with the prior fact — so W210, W211, W213,
W214, I230, O101, O108, O109, and S100 read one fact inside the fixed
point. `Existence`, with an `ExistenceTransfer` per
[completion path](#completion-path)
(`rust/tcl-registry/src/value_transfer/answers.rs`).

See also: [Value transfers § Existence](design/compiler/value-transfers.md#existence),
[Lattice](#lattice).

### Edge refinement

A fact that holds for one SSA version on one CFG edge and in the blocks
every executable path into which crosses that edge, without a new
definition: what a taken comparison, `in` test, `string is` test,
existence guard, or `switch` arm proves about its operand. The
condition's `Selection` transfer produces it and it names the domain it
refines, so `$x eq "a"` yields an exact value on the true edge while
`$x == 1` yields a range point and a numeric type and never the string,
and `$x < 5` the half-line an integer `x` lies on. Recorded as
`EdgeRefinement` (`rust/tcl-compiler/src/sccp.rs`): the solver reads the
exact values and finite sets, the type lattice the types, the ranges the
points and half-lines, and the existence rung its own.

See also: [Value transfers § Predicate refinement](design/compiler/value-transfers.md#predicate-refinement).

### Template word

The final argument of a substituting command, which the command reads
through itself instead of receiving already substituted — `subst {hello
$name}` reads `name` out of a braced word every other command treats as
literal text. The template-word
plan is the one fact its consumers share: which substitution kinds run,
from the switch operands the analysis proves; whether the word is braced,
and so whether its `$name` and `[…]` source text is readable at all; and
the script regions, variable reads, and backslash escapes in template
order. `TemplateWordPlan`
(`rust/tcl-registry/src/value_transfer/answers.rs`), read by W102, the two
template folders, extract-proc, and the dynamic-name barrier.

See also: [Value transfers § The template-word plan](design/compiler/value-transfers.md#the-template-word-plan).

### Evaluator route

The declared way an exact answer for one invocation is computed: a direct
registry-owned function over the shared cores, the shared expression
engine under a named language profile, a declared implementation run in
the bounded engine, or a declared absence that classifies the command and
evaluates nothing. The route is resolved with the binding and the selected
form and is always declared — purity classifies a command but never
supplies an evaluator, a cost bound, or its dependencies — and a route
that cannot support the requested target semantics declines instead of
answering under a default. `EvalRoute`
(`rust/tcl-registry/src/value_transfer/route.rs`), whose implementation
identity and revision enter every memo key.

See also: [Value evaluation § Three routes, declared on the spec](design/compiler/value-evaluation.md#three-routes-declared-on-the-spec).

### Admissibility

The proof that the target profile answers every release axis an
evaluation reads, before it runs. `Needs` is the closed set of those axes
— numeral and index grammar, the character model and indexing unit, the
integer tower, `binary` fields, `format` verbs, `string is` classes,
regexp features, list rendering, dict order, collation, byte strings,
source encoding, the platform, and the wall clock — and `ConstOps` is the
value model a direct-route core is handed once `admit` proves them, so an
ambiguous axis is a typed decline rather than a guess. `PLATFORM` and
`WALL_CLOCK` are never satisfiable, which keeps a clock- or host-reading
core off the route by construction instead of by a whitelist. Both are in
`rust/tcl-registry/src/value_transfer/const_ops.rs`.

See also: [Value evaluation § The admissibility set](design/compiler/value-evaluation.md#the-admissibility-set).

### Evaluator generation

The counter in the analysis context that changes whenever the set
or the health of a thread's evaluators changes — an engine host installed
or cleared, a hook quarantined. It enters every memo key once, so a worker
with no host and a worker with one never share an entry and an otherwise
identical query cannot silently change its answer. `EvaluatorGeneration`
(`rust/tcl-registry/src/value_transfer/context.rs`).

See also: [Value evaluation § The evaluator generation](design/compiler/value-evaluation.md#the-evaluator-generation),
[salsa](#salsa).

### Def-use chains

Per-SSA-value map of where each value is defined and where it is read.
The compiler builds one entry per SSA version and uses it to drive
liveness, dead-store elimination, inlining, and the data-flow graph.
Implemented in `tcl_compiler::def_use`.

```mermaid
flowchart LR
    DEF["x₁ = 42<br/>(def)"] --> U1["[expr $x + 1]<br/>(use)"]
    DEF --> U2["puts $x<br/>(use)"]

    style DEF fill:#e1f5fe
    style U1 fill:#e8f5e9
    style U2 fill:#e8f5e9
```

> Each SSA definition has exactly one def site and a list of use sites.

See also: [Def-use chains](design/compiler/def-use-chains.md).
KCS tag: `dataflow`.

### Data-flow graph

A directed graph of SSA values and the commands that produce and
consume them, derived from def-use chains. Downstream consumers query
it to answer "where does this value come from?" and "what depends on
this value?" without re-walking the IR.  Implemented in
`tcl_compiler::dataflow_graph`.

See also: [Data-flow graph](design/compiler/dataflow-graph.md).
KCS tag: `dataflow`.

### Memory-SSA

An extension of SSA that versions memory operations (array writes,
upvar aliases, namespace globals) the same way scalar SSA versions
values. Each memory write creates a new memory version; each memory
read points at the version it sees. Alias sets record which writes may
affect which reads. Implemented in `tcl_compiler::memory_ssa`.

```mermaid
flowchart LR
    M0["mem₀ (entry)"] --> W1["set arr(a) 1<br/>mem₁"]
    W1 --> W2["set arr(b) 2<br/>mem₂"]
    W2 --> R1["$arr(a)<br/>reads mem₂"]

    style M0 fill:#e1f5fe
    style W1 fill:#fff3e0
    style W2 fill:#fff3e0
    style R1 fill:#e8f5e9
```

> Each write produces a new memory version; reads point at the most
> recent version that could have written the cell they read.

See also: [Memory-SSA](design/compiler/memory-ssa.md).
KCS tag: `memssa`.

### Side-effects

Structured classification of what a command does beyond returning a
value: reads variables, writes variables, mutates memory, performs
I/O, raises exceptions, or has unknown effects. Used to decide whether
a call is a barrier for constant propagation, code sinking, and dead-
store elimination. Implemented in `tcl_compiler::side_effects`.

See also: [Side-effects system](design/compiler/side-effects-system.md).
KCS tag: `side-effects`.

### Trace

A Tcl callback attached to a variable (`trace add variable NAME ops
HANDLER`, or the deprecated `trace variable` / `vdelete` spellings)
that runs arbitrary script on every read, write, or unset of that
name. A read handler can run any command and a write handler can
rewrite the value being stored, so a use of a traced name is never
equivalent to its last literal assignment. Lowering records two
whole-module facts — `Module::traced_variables`, the literal names a
trace targets anywhere in the module, and
`Module::has_dynamic_variable_trace`, set when the target name is
itself computed, which forces every variable to be treated as traced.
SCCP, the propagation optimiser, and taint all consult them before
forwarding a value or dropping a store. Membership is registry-driven
(`Traits::ESTABLISHES_VARIABLE_TRACE`), never a hardcoded command
list. The flow-sensitive counterpart, which marks only the accesses
that follow the installing call, is the alias / observability lattice
in `tcl_compiler::var_observability`.

See also: [Constant folding and type inference](design/compiler/constant-folding-type-inference.md)
and [variable-trace dispatch](design/contracts/variable-trace-dispatch-and-introspection.md).

### Special variable

An interpreter-, `init.tcl`-, or platform-provided global that behaves
unlike a user variable: its write is observed by the runtime even when
the script never reads it back (`auto_path`), its read is always defined
(never read-before-set), and it may carry a write side-effect
(`tcl_precision`) or be a taint source (`env`, `argv`). Modelled in the
dialect-versioned `tcl_registry::special_vars` registry, which the
analyser, taint / side-effect passes, and hover provider consult instead
of hardcoding name lists. Dialect-aware — iRules provides the `static::`
namespace and BIG-IP `tcl_platform` keys but not `env` / `argv`.

See also: [Special-variable registry](design/registry/special-variable-registry.md).

### Rendered-value properties

A may/must lattice over the possible string contents of an SSA value
at each program point. It answers questions like "does this string
always start with `/`?", "can this ever contain a newline?", and "is
this provably one of a small finite set of values?". Implemented in
`tcl_compiler::rendered_properties`.

See also: [Rendered value properties](design/compiler/rendered-value-properties.md).
KCS tag: `rendered-props`.

---

### Value provenance

The finite set of *written constants* that can reach a variable use at a
program point, each carrying the source span of its defining literal
when that literal is written verbatim (the **writable provenance
span**). Computed by walking the SSA use-version's reaching definitions
through phi joins and pure copy chains
(`tcl_compiler::value_provenance`); any non-literal reaching definition
makes the site unprovable, the sound abstention. Drives the
constant-`$cmd` dispatch settlement: navigation anchors at the dispatch
head, while rename rewrites the defining literals.

See also: [Name resolution](design/analysis/name-resolution.md).

---

### Interpreter domain

The analyser's identity for one child interpreter: its literal `interp`
path (qualified against enclosing `interp eval` bodies), its safe state
and hide/expose deltas, and its deletion epoch (a deleted-and-recreated
path is a fresh domain). Evaluation bodies home under the synthetic
`@interp@<path>` namespace, unrepresentable in real Tcl, so a parent
namespace of the same name can never collide.

See also: [Name resolution](design/analysis/name-resolution.md).

---

### Source edge

The record that one document loads another via `source` — the workspace
index uses these edges to re-home a sourced file's definitions under
each source site's namespace and to rewrite `source` literals when a
file is renamed. A `source` call that can never execute (hidden in a
safe interpreter) contributes no edge.

---

## Phase 7 — Interprocedural analysis and specialised passes

### Compilation unit

Every compiled artefact for one source document, held in a single
value. The unit carries the source text, the lowered [IR](#ir) module,
the module [CFG](#cfg), and one **function unit** per top-level body,
procedure, `TclOO` method, and `apply` / `namespace eval` body. Each
function unit in turn carries that function's CFG, [SSA](#ssa) form,
[def-use chains](#def-use-chains), and the core-analysis lattices
([SCCP](#sccp), [types](#type-inference), [taints](#taint-analysis),
and [rendered-value properties](#rendered-value-properties)). The
[interprocedural summary](#ipa) and the caller-scope facts hang off the
unit as a whole. A pass reads what it needs from the unit rather than
re-lexing or re-lowering, and the unit is also the scope the
interprocedural passes reason about — "every call site" means every
call site in this unit, which is why [unit linkage](#unit-linkage)
exists to say when that is not the whole story. Defined as
`CompilationUnit` (and `FunctionUnit`) in
`tcl_compiler::compilation_unit`, built by
`CompilationUnit::build_with_options`; the language server takes one
per document from the [salsa](#salsa) `compilation_unit` query in
`tcl-lsp-db`.

See also: [Compilation unit contracts](design/compiler/compilation-unit-contracts.md)
and [Compilation unit scope](design/compiler/compilation-unit-scope.md).

### Unit linkage

The registry-declared fact that a file is part of a **bigger program**, and
so has callers its own compilation unit cannot enumerate. Carried as `Traits`
bits on the command specs — `PROVIDES_PACKAGE` (`package provide`),
`EXPORTS_COMMAND` (`namespace export`), `LOADS_EXTERNAL_UNIT` (`source`,
`load`, `package require`) — and read generically via
`CommandRegistry::unit_linkage`, so no command name appears in the compiler.
The interprocedural constant seed refuses to treat a file's visible call
sites as the complete caller set once a linkage trait is present, unless the
host supplied cross-file call-site evidence. See
[compilation-unit-scope.md](design/compiler/compilation-unit-scope.md).

### Call-site evidence

The per-callee, per-argument-position record of what every resolvable call
passes — `CallSiteEvidence` in `tcl_compiler::unit_scope`. Merging evidence
from another file is *monotone*: it adds values, unknowns, and observed
argument counts, so a second file can retract a constant fold but never
manufacture one. An **opaque caller** (a deferred `-command` prefix, a
`rename`, an import binding a new name) is recorded as "a call site exists
whose arguments are unknown" rather than being left out.

### IPA

Interprocedural Analysis — walks every proc in the compilation unit
and records a `ProcSummary` for each one. The summary captures the
proc's pure/impure classification, its side-effect set, the taint
colours it propagates, and any constant return value it can prove.
Downstream passes (ICIP, taint, optimiser) query summaries to decide
whether a call site can be folded, inlined, or sunk without re-
walking the callee's body. Implemented in
`tcl_compiler::interprocedural`.

```mermaid
flowchart LR
    P1["proc double x"] -->|"summarise"| S1["ProcSummary<br/>pure=true<br/>returns 2*x"]
    P2["proc append_log msg"] -->|"summarise"| S2["ProcSummary<br/>pure=false<br/>writes log"]
    S1 --> ICIP["ICIP: fold [double 21] → 42"]
    S2 --> BARRIER["taint: treat call as barrier"]

    style S1 fill:#e8f5e9
    style S2 fill:#ffcdd2
```

> Each proc becomes a `ProcSummary`; call sites query the summary
> instead of re-analysing the callee.

See also: [Interprocedural analysis](design/compiler/interprocedural-analysis.md).
KCS tag: `ipa`.

### Transfer summary

The caller-visible transfer of one procedure: which caller places
its name arguments denote and what happens to each in order, the places
outside its frame it may write, its result shape, its completion domain,
and its effect footprint. It is derived from the callee's own analysis
over the seedless lattice — parameters `Overdefined`, no call-site seeds —
so it holds for every caller, while a value exact only under a seed
belongs to the argument-sensitive re-run instead. One summary per
procedure, context-insensitive, composed bottom-up over the call graph
beside [`ProcSummary`](#ipa): `TransferSummary` in
`rust/tcl-compiler/src/interprocedural/transfer.rs`.

See also: [Value transfers § Proc-level transfer summaries](design/compiler/value-transfers.md#proc-level-transfer-summaries).
KCS tag: `ipa`.

### Guard identity

The stable identity a runtime attaches to a command it registered from a
registry spec — `GuardIdentity` in `rust/tcl-runtime-api/src/guard.rs`, an
intrinsic's stable id packed with its semantics key. The key is one per
intrinsic (the intrinsic's own stable id, its revision, and a release
variant that only `string length` has more than one of), so an intrinsic
whose guarded contract changes invalidates its own guards and no other's.
Compiled code that wants to take an intrinsic fast path asks the runtime to
attest the identity of the live command first, and falls back to generic
dispatch when it cannot. This is intrinsic guard *eligibility*, distinct
from the command-binding provenance check (`command_binding_matches`) that
re-resolves every specialised site at admission. An intrinsic also belongs to a
family (`IntrinsicId::family`): a `Value` member computes from its arguments
alone, and a Family-B member reaches a runtime's variable store or channel
and so takes the variable-trace domain, which a guard request for it must
cover or the runtime refuses it. Both runtimes attach
identities by a sweep after registration, to every builtin whose spec
declares an intrinsic, from the generation they are pinned to and never from
a pack overlay, and key them by the command's token generation: a guard's
check resolves the
guarded name afresh and needs an attestation at the token it reaches, so
defining, renaming or aliasing another command leaves a guard alone, the
profile pin keeps the identities, and replacing, deleting, renaming away or
hiding the guarded command drops its guards.
See [Registry consumer contracts](design/compiler/registry-consumer-contracts.md).

KCS tag: `codegen`.

### ICIP

Interprocedural Constant/Inline Propagation — evaluates procedure calls
with known constant arguments at compile time and replaces the call with
the result.  Reported as `O103`.  The foldability facts come from the
callee's [`ProcSummary`](#ipa) — `can_fold_static_calls` and
`constant_return` in `tcl_compiler::interprocedural`.  Two sites in
`tcl_compiler::optimiser::propagation` consume them:
`try_o103_proc_fold()` rewrites a `[proc …]` command substitution
inside another call's arguments, and `try_fold_static_proc_call()`
handles the bare statement form, which stays hint-only because folding
`::answer` to `42` there would leave an invalid command name.

```mermaid
flowchart LR
    CALL["[double 21]"] -->|"evaluate body<br/>with n=21"| BODY["expr {21 * 2}"]
    BODY -->|"fold"| RESULT["42"]

    style CALL fill:#e1f5fe
    style RESULT fill:#e8f5e9
```

See also: [Optimisation passes](design/compiler/optimisation-passes.md)
and [IPA](#ipa). KCS tag: `ipa`.

### LICM

Loop-Invariant Code Motion — hoists computations that produce the
same value on every iteration out of the loop body. Reported as
`O106`. The safety check uses GVN numbers and memory-SSA to confirm
that the hoisted expression's inputs do not change inside the loop.
See `tcl_compiler::gvn`.

```mermaid
flowchart LR
    subgraph before
        B1["set n [llength $xs]"] --> B2["for {} {$i < [llength $xs]}"]
    end
    subgraph after
        A1["set n [llength $xs]"] --> A2["for {} {$i < $n}"]
    end
    before -->|"O106: hoist [llength $xs]"| after

    style B2 fill:#ffcdd2
    style A2 fill:#e8f5e9
```

See also: [Optimisation passes](design/compiler/optimisation-passes.md).
KCS tag: `licm`.

### Tail-call optimisation

A family of transformations that turn a proc's recursive tail call into a
`tailcall` command (`O121`), or fully iterative code when every call
is a tail call (`O122`). The pass walks the IR structurally and visits
only the [tail positions](#tail-position) of a proc body, so a call
with any work left to do after it is never a candidate. `O121` is
suppressed on dialects whose base Tcl version predates `tailcall`
(Tcl 8.6, TIP 327) — `f5-irules` and `tcl8.4` / `tcl8.5` profiles
among them. `O123` is an accumulator-introduction hint for procs that are
almost but not quite tail-recursive. Implemented in
`tcl_compiler::optimiser::tail_call`.

```mermaid
flowchart TD
    REC["proc fact {n acc}<br/>  if {$n == 0} {return $acc}<br/>  return [fact [expr {$n-1}] [expr {$n*$acc}]]"]
    REC -->|"O121: tailcall"| TC["replace return-call<br/>with tailcall"]
    REC -->|"O122: while loop"| WL["recast as iterative while"]

    style REC fill:#e1f5fe
    style TC fill:#e8f5e9
    style WL fill:#e8f5e9
```

See also: [Tail-call recursion optimisation](design/compiler/tail-call-recursion-optimisation.md).
KCS tag: `tail-call`.

### Tail position

The place in a proc body where a call is the last thing the body runs:
the final statement of the body, or the final statement of every branch
of an `if` / `elseif` / `else` or `switch` that ends it. A `return`
whose value is a single command substitution counts as well, so
`return [f $n]` is a tail call but `return [a][b]` is not. A call
anywhere else — inside `expr`, `catch`, `try`, a loop body, or a nested
command substitution — is not in tail position, and `O121` / `O122`
leave it alone. The walk that collects them is `collect_tail_sites` in
`tcl_compiler::optimiser::tail_call`.

See also: [Tail-call recursion optimisation](design/compiler/tail-call-recursion-optimisation.md).
KCS tag: `tail-call`.

### Constant folding

Compile-time evaluation of expressions whose inputs are all known
constants, so the runtime sees the result directly instead of the
computation. Covers constant propagation (`O100`), integer expression
folding (`O101`), a variable's single reaching literal load forwarded
to its use sites (`O102`), redundant-nested-`[expr]` removal (`O115`),
list folding (`O116`, `O118`), and string-compare simplification
(`O117`). Implemented in `tcl_compiler::optimiser::propagation`.

`O102` forwards a variable's literal value into its use sites — a
pure-literal `[expr {...}]` substitution with no propagated variable
is `O101`'s own fold instead. The two commonly co-fire: propagating a
literal into an `[expr {...}]` operand (`O102`) frequently exposes an
`O101` fold of the resulting expression, as below.

```mermaid
flowchart LR
    IN["set a 5\nset x [expr {$a + 3}]"] -->|"O102: forward, then O101: fold"| OUT["set x 8"]

    style IN fill:#e1f5fe
    style OUT fill:#e8f5e9
```

See also: [Optimisation passes](design/compiler/optimisation-passes.md)
and [Constant folding and type inference](design/compiler/constant-folding-type-inference.md).
KCS tag: `const-fold`.

### Strength reduction

A family of peephole transformations that replace an expensive operation
with a cheaper one that computes the same value: `$x ** 2` becomes
`$x * $x`, `$x % 8` becomes `$x & 7`, and so on. The pass fires as
part of expression simplification and is reported under `O113`.
Implemented in `tcl_compiler::optimiser::propagation`.

See also: [Optimisation passes](design/compiler/optimisation-passes.md).
KCS tag: `strength-reduce`.

### Pattern recognition

The optimiser pass that matches a whole source idiom rather than a
single expression, and rewrites it to the shorter form Tcl already
provides: `set x [expr {$x + 1}]` becomes `incr x` (`O114`), length
arithmetic in an index argument becomes `end` / `end-N` (`O128`), a
write-only `set` plus `append` / `lappend` build chain collapses into
one literal `set` (`O104`, `O130`), and three or more contiguous
constant `set`s suggest a single `lassign` (`O119`, hint-only). Each
rewrite is gated on the variable being provably safe to fold — an
`O114` rewrite needs every SSA version of the name to be an integer,
because `expr` promotes a float operand where `incr` raises an error.
Implemented in `tcl_compiler::optimiser::pattern_recognition`.

See also: [Optimisation passes](design/compiler/optimisation-passes.md).
KCS tag: `pattern`.

### GVN

Global Value Numbering — an optimisation that detects redundant
computations by assigning a canonical identity to each expression.  See
`tcl_compiler::gvn`.

See also: [Optimisation passes](design/compiler/optimisation-passes.md).
KCS tag: `gvn`.

### CSE

Common Subexpression Elimination — detects when the same pure computation
is evaluated more than once and suggests extracting it to a variable.
Part of the GVN pass, reported as `O105`.  See `tcl_compiler::gvn`.
Reusing a *command* result additionally requires a
[dispatch-stability proof](#dispatch-stability-proof).

```mermaid
flowchart TD
    A["set a [HTTP::uri]"] --> B["set b [HTTP::uri]"]
    B -.->|"O105: redundant"| FIX["set _uri [HTTP::uri]<br/>set a $_uri<br/>set b $_uri"]

    style B fill:#ffcdd2
    style FIX fill:#e8f5e9
```

See also: [Optimisation passes](design/compiler/optimisation-passes.md).
KCS tag: `cse`.

### Dispatch-stability proof

The typed, per-call-site evidence that Tcl's mutable dispatch machinery cannot
change *which* command an invocation runs, and cannot observe it running.
Produced by `tcl_compiler::dispatch_proof` as a `SiteDispatchProof`, which
records the registry dispatch-dependency domains proven stable at that site,
the [world-state contents lattice](#world-state-contents-lattice) versions the
value key must pin, and whether every operand word is admissible.  Without a
complete proof [GVN](#gvn) declines to report a repeated command as
[CSE](#cse), because a referentially transparent result is not the same thing
as an observationally removable call — an execution trace, `rename`, alias,
ensemble, `unknown` handler, or interpreter-policy change makes the second call
visible.

See also: [Dispatch-stability proofs](design/compiler/dispatch-stability-proof.md).
KCS tag: `gvn`.

### World-state contents lattice

The bounded abstract state that a dispatch-stability proof is read from: a
forward dataflow [lattice](#lattice) over the executable semantic graph that
tracks, per dispatch domain, whether the domain provably still holds its
declared entry contents and has no live observer.  Command bindings and
`TclOO` dispatch use changed-subject ledgers, traces use saturating
registration-count intervals per target, namespace lookup, namespace
`unknown`, and interpreter policy use stability flags, and variable aliases use
a link ledger.  Every ledger is bounded and widens to top on overflow; unknown
and dynamic transitions widen conservatively.  Entry contents come from an
explicit `DispatchEntryAssumption` contract, never from a "nothing was seen in
this file" heuristic.  Implemented in `tcl_compiler::dispatch_proof`, alongside
the world-state SSA versioning in `tcl_compiler::world_state_ssa`.

```mermaid
flowchart BT
    ENTRY["entry contract<br/>(contents asserted)"]
    PART["partly changed<br/>(named subjects, counted traces)"]
    TOP["widened<br/>(top — nothing proven)"]
    ENTRY --> PART --> TOP

    style ENTRY fill:#e8f5e9
    style PART fill:#e1f5fe
    style TOP fill:#ffcdd2
```

> Contents flow upward.  A join keeps the weaker side, so a trace live on
> either predecessor blocks reuse after the merge.

See also: [Dispatch-stability proofs](design/compiler/dispatch-stability-proof.md).
KCS tag: `dataflow`.

### DCE

Dead Code Elimination — removes code whose result is never used.  `O107`
(basic DCE), `O108` (aggressive DCE following statement liveness), `O109`
(dead store elimination).  See `tcl_compiler::optimiser::elimination`.

```mermaid
flowchart TD
    S1["set x 42"] --> S2["set y 99"]
    S2 --> S3["return $x"]
    S2 -.->|"O109: y never read"| DEAD["dead store"]

    style S2 fill:#ffcdd2
```

See also: [Optimisation passes](design/compiler/optimisation-passes.md).
KCS tag: `dce`.

### InstCombine

Instruction Combine — canonicalises and simplifies expressions by
applying algebraic identities (e.g. `$x * 1` → `$x`, DeMorgan's law).
Reported as `O110`.  See
`tcl_compiler::optimiser::helpers::expr_simplify`.

See also: [Optimisation passes](design/compiler/optimisation-passes.md).
KCS tag: `instcombine`.

### LCP

Loop Constant Propagation / Code Sinking — moves invariant assignments
out of the hot path into the specific branch that uses them.  Reported
as `O125`.  See `tcl_compiler::optimiser::code_sinking`.

```mermaid
flowchart TD
    BEFORE["set msg &quot;error&quot;<br/>if {cond} { ... } else { log $msg }"]
    BEFORE -.->|"O125: sink into<br/>branch that uses it"| AFTER["if {cond} { ... } else {<br/>  set msg &quot;error&quot;<br/>  log $msg<br/>}"]

    style BEFORE fill:#ffcdd2
    style AFTER fill:#e8f5e9
```

See also: [O125 code sinking](design/compiler/o125-code-sinking.md).
KCS tag: `code-sinking`.

### Unused procs elimination

Comments out procs that are defined but never called from any iRule
event or from another reachable proc. The pass walks the call graph
from every event entry point, marks every reachable proc as live,
and turns anything unreached into a `# ` commented-out block so the
reader can see what the pass did. Reported as `O124`. Implemented in
`tcl_compiler::optimiser::unused_procs`.

```mermaid
flowchart LR
    EV1["when HTTP_REQUEST"] --> P1["proc handle_req"]
    P1 --> P2["proc parse_uri"]
    P3["proc legacy_helper<br/>(never called)"] -.->|"O124: comment out"| DEAD["# proc legacy_helper ..."]

    style P1 fill:#e8f5e9
    style P2 fill:#e8f5e9
    style P3 fill:#ffcdd2
    style DEAD fill:#ffcdd2
```

See also: [O124 unused iRule procs](design/compiler/optimiser-o124-unused-irule-procs.md).
KCS tag: `unused-procs`.

### Escape tag

One of two values — `LOCAL` or `FRAME` — attached to each Tcl variable
in a procedure by the var-escape analysis. A `LOCAL` variable is kept in
a WASM local slot (fast); a `FRAME` variable is spilled to the runtime
frame so the interpreter, an `upvar` alias, or a dynamic `set $name`
can observe it by name. The top of the lattice is `FRAME`; joins use
the "any FRAME wins" rule. Defined by `EscapeTag` in
`tcl_compiler::var_escape::types`.

See also: [Var-escape analysis](design/compiler/var-escape-analysis.md).
KCS tag: `var-escape`.

### Frame-only var

Short-hand for a Tcl variable whose escape tag is `FRAME`. The WASM
codegen bypasses the WASM local slot for frame-only vars: reads,
writes, and existence checks go through the runtime frame by name
rather than through a fast local slot. The escape decision comes from
`tcl_compiler::var_escape`; the emitter is `tcl_compiler::codegen::wasm`.

### Var-escape analysis

Per-proc + interprocedural static analysis that decides which Tcl
variables must live in the runtime frame. Handles `upvar`, `global`,
`variable`, dynamic `set $name` / `incr $name`, literal and dynamic
`eval`, `uplevel`, and the frame-inspecting `info` subcommands. Runs a
worklist fixpoint over `direct_callees` to fold callee `upvar` source
sets back into callers. Implemented in `tcl_compiler::var_escape`.

### Taint analysis

Determines whether values originate from untrusted sources (user input).
Uses `TaintLattice` in `tcl_compiler::taint`.

```mermaid
flowchart LR
    SRC["HTTP::header value Host<br/>(taint source)"]
    SRC -->|"TAINTED"| TOL["string tolower<br/>(passes taint through)"]
    TOL -->|"TAINTED"| SINK["HTTP::respond body<br/>(taint sink)"]
    SINK -->|"IRULE3001"| WARN["⚠ XSS warning"]

    style SRC fill:#ffcdd2
    style SINK fill:#ffcdd2
    style WARN fill:#fff3e0
```

See also: [Taint analysis](design/compiler/taint-analysis.md).
KCS tag: `taint`.

### Taint colour

A `Flag` enum describing safety properties of tainted data (e.g.
`CRLF_FREE`, `URL_ENCODED`, `HTML_ESCAPED`).  Colours compose with `|`
and join by intersection (`&`) — only properties shared by all incoming
paths survive.  Defined by `TaintColour` in `tcl_registry::taint`.

```mermaid
flowchart TD
    T1["Path A:<br/>TAINTED | HTML_ESCAPED"]
    T2["Path B:<br/>TAINTED"]
    T1 --> JOIN["φ join: intersection"]
    T2 --> JOIN
    JOIN --> RESULT["TAINTED<br/>(HTML_ESCAPED lost —<br/>not on all paths)"]

    style T1 fill:#e8f5e9
    style T2 fill:#ffcdd2
    style RESULT fill:#ffcdd2
```

> Colours join by intersection: only properties present on **all** incoming
> paths survive the merge.

See also: [Taint analysis](design/compiler/taint-analysis.md).
KCS tag: `taint`.

### Taint source

A command whose return value introduces tainted data (e.g. `HTTP::host`,
`HTTP::uri`).  Declared via the `taint_source` colour on the command's
`CommandSpec` (`tcl_registry::spec`).

See also: [Taint analysis](design/compiler/taint-analysis.md).
KCS tag: `taint`.

### Taint sink

A dangerous argument position where tainted data can cause harm (XSS,
header injection, SSRF).  Classified by `classify_sink()` in
`tcl_compiler::taint`.

See also: [Taint analysis](design/compiler/taint-analysis.md).
KCS tag: `taint`.

### Finding

One producer's diagnostic before any policy is applied: its code as the
one catalogue spells it, its span in the analysis form of the text, the
producer's default severity, its message, fixes whose ranges are
independent of the span, an optional adapter payload, and which producer
emitted it. A producer emits findings and reads no policy: it filters
nothing and never chooses the severity that is displayed, and when it
skips its own calculation for a disabled code the policy step still
records the decision. `Finding` in `tcl_lsp_core::diagnostic_policy`, with
a conversion from every producer type in the tree.

See also: [Diagnostic policy § The finding](design/compiler/diagnostic-policy.md#the-finding).

### Diagnostic policy

The single value holding every decision that can hide or relabel
a [finding](#finding): whether this file reports at all, whether byte
evidence forces abstention, the resolved per-code decision with the scope
layer that won it, the severity overrides, the optimiser master switch and
profile, the shimmer switch, the overlap owners, and the directive facts
the front end supplies. One pure `apply` over it is what every
surface calls, so the editor, the CLI, the MCP tools, the code-action
provider and `tcl opt` hold no second copy of any step and parity between
them is a property of the code. `Policy` in
`tcl_lsp_core::diagnostic_policy`, built by `PolicyBuilder` from the
configuration layers, lowest first.

See also: [Diagnostic policy § The policy](design/compiler/diagnostic-policy.md#the-policy),
[Diagnostic report](#diagnostic-report).

### Diagnostic report

The output of applying a [diagnostic policy](#diagnostic-policy):
every [finding](#finding) paired with its outcome — shown, with the
resolved severity and LSP tag, or suppressed, with the reason that
suppressed it. Nothing is deleted, so "why is this code not firing" has
one answer any surface can read, and the pairs keep the producers' order,
so two surfaces given the same findings and the same policy produce the
same report. A **gap** is a code the policy turned off, or that the
surface never ran at all — the diagnostics verbs and tools declare the
optimiser this way, since they never run it — that no finding in the
report carries; the report still explains it, rather than leaving it to
read as clean. Two renderings show a report's hidden half: the
`--show-suppressed` flag on `tcl diag` and `tcl lint`, and the
`suppressed` array on the MCP diagnostic payloads, each listing a
suppressed finding and a gap with its reason — a producer the surface
never ran as one row per reason, its codes listed together
(`optimiser not run on this surface`). `Report` and `NotRun` in
`tcl_lsp_core::diagnostic_policy`.

See also: [Diagnostic policy § The outcome](design/compiler/diagnostic-policy.md#the-outcome),
[Diagnostic policy § Adapters](design/compiler/diagnostic-policy.md#adapters).

---

### Workspace index

The language server's cross-file table of declarations, invocations, source
edges and package facts. A source-site view records the names a file defines
under a particular calling namespace. Native servers can restore validated
disk facts from a saved index after a restart. The index explorer can cross
from a stored reference to its related record and field.
[Workspace index persistence](design/rust/workspace-index-persistence.md)

## Phase 8 — Bytecode codegen

### Compiled artefact

Executable bytecode together with the target facts that authorised it. In
TclVM, `CompiledUnit` owns a `FunctionAsm` plus the dialect-profile, command,
and compile-service provenance under which it was validated, and the
[manifest](#artefact-identity-manifest-and-runtime-context) of the module it
came from. The compiler
provenance records either the service generation that produced the assembly or
an explicit foreign-artifact admission. Consumers carry that unit intact into
an activation, so old assembly cannot be labelled with new provenance after a
runtime mutation.

See also: [TclVM compiled-artifact provenance](design/contracts/vm-compiled-artifact-provenance.md).
KCS tag: `codegen`.

### Codegen

The last pass of the compiler. Walks the optimised CFG/SSA function
and emits Tcl bytecode plus a local variable table, a jump table,
and a peephole-optimised instruction stream. Codegen is the point at
which an IR program becomes something the Tcl VM (or `tclsh`) can
run byte-for-byte. Implemented under `tcl_compiler::codegen`.

```mermaid
flowchart LR
    SSA["optimised SSA"] --> LIN["linearise"]
    LIN --> EMIT["emit instructions"]
    EMIT --> PEEP["peephole"]
    PEEP --> BC["bytecode + LVT"]

    style BC fill:#e8f5e9
```

See also: [Codegen internals](design/compiler/codegen-internals.md)
and [Codegen module map](design/compiler/codegen-module-map.md).
KCS tag: `codegen`.

### Codegen optimisation pass

One of the twelve individually selectable semantic/AOT transformations the
WASM emitter may use — `native-lowering`, `representation-inference`,
`trace-barrier-elision`, `cell-demotion`, `direct-proc`, `frame-elision`,
`native-integer` and the rest, enumerated by
`tcl_compiler::semantic_optimisation::SemanticOptimisationPassId`. A pass
authorises a *semantic* specialisation, not a target instruction sequence; a
backend consumes an enabled pass only once its own requirements are met.

Distinct from an optimisation *code* (`O1xx`), which is a **source-rewrite**
the analyser suggests and `tcl opt` applies — see
[Optimisation passes](design/compiler/optimisation-passes.md). A codegen pass
changes what the compiler emits, never the source.

**Every pass is off by default**, so an unflagged `tcl compwasm` and an
untouched compiler explorer show the *generic lowering* — a module that hands
each command back to the interpreter through `tcl_eval_code` rather than
compiling it. Select them with `--codegen-passes` on `tcl compwasm` /
`tcl explore`, or the explorer's *Codegen passes* toggles; `native-tier` is
the group name for the four the native tier enables.

See also: [WASM explorer view](design/contracts/wasm-explorer-view.md)
§ *Optimisation passes*.
KCS tag: `codegen-passes`.

### Native proc entry

The compiled body of a Tcl `proc`: a function an emitted WASM module defines
and installs into the runtime's shared indirect function table, so the runtime
calls it instead of interpreting the proc's source body. A wasm32 function
pointer *is* an index into that table, so "the entry" is just that index
travelling across the ABI — `tcl_codegen_proc_define_native`'s last argument,
and `ProcDef.native` on the runtime side.

It lives on the proc's definition rather than in a side table, so redefining
the proc drops it, `rename` carries it, and deleting the proc frees it, with
nothing to invalidate.

The runtime keeps the whole call protocol: arity checking and `wrong # args`,
the call frame in the proc's namespace, `info level`'s words and the formal
binding all happen before the entry runs, and the return boundary, the
procedure error frame and frame teardown all happen after. The entry supplies
only the body, and pushes neither a frame nor an activation of its own. It may
also **decline** — before any observable effect — and the runtime then runs the
source body in the frame it already prepared. A live step trace forces the
source body too, since a natively lowered command never reaches the dispatcher
and so would fire no `enterstep`.

See also: [WASM codegen](design/compiler/wasm-codegen.md)
§ *The shared function table*.
KCS tag: `codegen`.

### LVT

Local Variable Table — maps variable names to integer slot indices for
fast access inside procedures.  See `LocalVarTable` in `tcl_bytecode`.

```mermaid
flowchart LR
    subgraph "Top level (no LVT)"
        TL1["push &quot;x&quot;"] --> TL2["loadStk"]
    end
    subgraph "Inside proc (LVT)"
        PR1["loadScalar1 %v0"]
    end

    style TL1 fill:#ffcdd2
    style PR1 fill:#e8f5e9
```

> Inside a `proc`, LVT-indexed access (`loadScalar1 %v0`) replaces the
> slower name-based `loadStk`.  Slot 0, 1, … are assigned in parameter
> order.

See also: [Codegen internals](design/compiler/codegen-internals.md).
KCS tag: `codegen`.

### ValueOps

The value-representation abstraction the runtimes share. It is the trait
(`ValueOps` in `tcl_syntax::value`) through which the shared command
bodies in `tcl-cmd-core` create and inspect Tcl values — `new_str`,
`new_int`, `new_list`, `as_str`, `as_int`, and so on — without knowing
how any one runtime stores them. Each runtime supplies its own
`Value` handle and keeps construction, shimmer caching, interning, and
result-object building to itself; the trait monomorphises per
implementor, so the shared command logic costs zero dynamic dispatch.
This is the seam that lets the bytecode VM and the host-native runtime
execute one set of command bodies over different value representations.

KCS tag: `codegen`.

### C extension shim

The crate `rust/tcl-cshim`: an adapter that hosts a command written against
the C Tcl API (`Tcl_CreateObjCommand`, `objv`, `Tcl_SetObjResult`) behind the
engine-neutral Tcl extension interface (`tcl-engine-api`), so it runs on
whichever engine the host picked. It is the native host of the authored,
API-compatible `tcl.h` (`runtime/rust/include/tcl.h`) that is the C hosting
contract, beside the WASM host, so one extension source compiles for both. Its
`Tcl_Obj` values keep the layout that header declares, and cross the interface
as typed values, not text. Shimmed extensions are *trusted native code*: loaded
only by host configuration, never by a spec pack.

See also: [The C Tcl extension shim](design/runtime/c-extension-shim.md),
[C Tcl extension → WASM ABI § 7](design/runtime/c-extension-abi.md#7-header-scope).

### Runtime backing

The per-command registry fact naming how a described command's executable
behaviour arrives at run time, in four variants — `CommandSpec::runtime_backing`,
a `RuntimeBacking` in `rust/tcl-registry/src/runtime_backing.rs`: a shipped
builtin attested by its registry identity; a Tcl body, with the source its
text comes from — a path into the package's own installed source, or text
carried in the pack, which is reported at load and turns its sites plain on
the first mismatch; a command the host registered natively, a shimmed C
command or an embedder's own handler, attested by a
[guard identity](#guard-identity) and never by a procedure definition; or
nothing that executes the command in the target runtime, which is also what a
spec that declares nothing reads as. Every core Tcl command declares one; a
pack states it with `runtime_backing`, and an override keeps a shipped
command's. Each runtime reports what it registered (`backing_report`, as a
`RegisteredBacking`: a handler, a `TclOO` object, a definition from the Tcl
library it embeds, a handler that only refuses, or nothing), and `cargo xtask
command-backing` holds every core command's declaration to the WASM runtime's
answer. A Tcl body a pack declares is a **reference body**: the text of the
`proc` that defines the command, which the compiler inlines into the procedures
that call it, recording the procedure binding and a claim of the kind of
backing so the runtime can attest it at admission or fall back to generic
dispatch (`inline_reference_bodies`, `rust/tcl-compiler/src/inlining/`). A body the
bounded host can run is also the command's declared implementation at analysis
time when its author says `-evaluate` beside it
(`rust/tcl-registry/src/value_transfer/reference_body.rs`); the author's word is
required because the engine emulates an older release imperfectly. No other
backing is read that way. See
[Registry consumer contracts § What the artefact records per rung](design/compiler/registry-consumer-contracts.md#what-the-artefact-records-per-rung).

KCS tag: `codegen`.

### Dependency tier and codegen capability

How far the package that ships a spec pack sits from the workspace root, and
what a pack at that distance may declare. The tier — `DependencyTier` in
`tcl_dialect::model` — is the workspace's own package (the root), a package
the root manifest names in `require` (direct), one reached only through
another package (transitive), or one named only in `dev-require`
(development). Discovery computes it from the `tclpkg.lock` beside the
project's manifest, never from what a package's own manifest claims; a pack
no package ships, and a pack in a project with no lockfile, have none, and
below a project with a lockfile a package that file does not place is
transitive. A manifest's `spec` directive may ask for a tier of its own, and
the request is held no nearer the root than the package's position gives it
(`tier::clamp_requested` in `rust/tcl-pkg-model/src/tier.rs`). The capability —
`CodegenCapability::for_tier` in `rust/tcl-registry/src/model/capability.rs` —
is the matrix over it: the root may declare everything, a direct dependency
an `alias_of` and a [runtime backing](#runtime-backing) but no codegen-axis
stamp and no Tcl body (a reference body), and a transitive or development
dependency none of them. It is a
second gate beside the discovery tier's provenance gate, and a declaration
must pass both. See
[Registry consumer contracts § Dialects and packages](design/compiler/registry-consumer-contracts.md#dialects-and-packages).

KCS tag: `codegen`.

### Site claim and pack fact stamp

The record one specialised call site carries in a compiled artefact
(`SiteClaim` and `PackFactStamp`, `rust/tcl-runtime-api/src/site_claim.rs`), with
the codegen rung as the variant: generic dispatch claims nothing; a pack-facts
site records the facts its specialisation rests on; an alias site adds the
command binding identity the VM's alias hop resolves; and a reference-body site
adds the procedure binding and the kind of [runtime backing](#runtime-backing)
(`BackingKind`), which the VM requires to be a Tcl body. A shipped-implementation
claim is not built. The stamp is which pack facts a site rests on — the pack
name, its content hash, the vocabulary version, the registry overlay generation,
and the evaluator revision behind any declared implementation — so a changed
pack invalidates the artefact instead of silently changing its meaning. See
[Registry consumer contracts § What the artefact records per rung](design/compiler/registry-consumer-contracts.md#what-the-artefact-records-per-rung).

KCS tag: `codegen`.

### Artefact identity manifest and runtime context

What an artefact says about the world it was compiled for, and the runtime's
statement of the world it is pinned to, in one shape. The manifest —
`ArtefactIdentityManifest` in `rust/tcl-runtime-api/src/manifest.rs` — is the
ABI version (a fingerprint of the code-generation ABI's import table), the
environment, release and build, the package floors in force, the pack facts
any site claims, the hash of the intrinsic table the emitter keyed against, and
the revision of the Tcl library both runtimes embed. A bytecode module carries
it as `ModuleAsm::manifest`, and the VM's compiled unit keeps it; a WASM module
carries it as the custom section `tcl.manifest`. The runtime context —
`RuntimeContext`, resolved through the same ingress the compiler uses by
`Vm::pin_context` and `Interp::pin_context` — is the environment, release
point, build, package floors and registry overlay generation a runtime is
pinned to, where an overlay nothing has installed is an error. The two are
compared as a whole, and a field that disagrees refuses the codegen rungs that
rest on it and no others: the ABI and the world refuse every rung, the packs
and package floors rungs 1 and 2, the intrinsic table and the embedded library
the specialisations resting on a shipped implementation's identity. See
[Registry consumer contracts § Consequences for the runtimes](design/compiler/registry-consumer-contracts.md#consequences-for-the-runtimes).

See also: [TclVM compiled-artifact provenance](design/contracts/vm-compiled-artifact-provenance.md).
KCS tag: `codegen`.

### salsa

The incremental query and database framework that powers the LSP's
on-keystroke recomputation. A single memoised query graph (in
`tcl-lsp-db`) replaces hand-maintained caches: inputs such as
`SourceFile` and `AnalyserConfig` feed `#[salsa::tracked]` queries that
wrap the pure, deterministic functions in `tcl_compiler` and
`tcl_lsp_core`. salsa owns memoisation and dependency-precise
invalidation, so when one input changes only the queries that actually
depended on it re-run — there is no manual cache eviction. Results are
shared by `Arc` rather than deep-cloned, and the database is cloneable
so a worker thread can answer queries against a snapshot while the main
thread sets new inputs.

KCS tag: `codegen`.

## BIG-IP

### VEX

Vulnerability Exploitability eXchange. A machine-readable statement of how a
known vulnerability applies to a specific product or deployment. The BIG-IP
report uses CycloneDX VEX to record a CVE’s applicability and the configuration
evidence behind it. [BIG-IP VEX contract](design/f5/bigip-vex.md)

### iControl REST transaction

A BIG-IP REST object that queues configuration operations for appliance
validation and commit. The coordination header associates a request with
the transaction. Conflict protection requires a write precondition that
the target enforces at commit. [Shared REST design](design/f5/bigip-rest-workspace-sync.md)

### Configuration authority

The standalone appliance or sync group responsible for specific BIG-IP
resources. The estate plan assigns a designated writer and tracks
convergence through the authority's own membership.
[Estate operations](design/f5/bigip-estate-operations.md)

### BIG-IP estate virtual transaction

An estate plan executed through a journal. It coordinates local commits
and compensates completed changes in reverse dependency order on failure. The worker preflight
checks the intended forward operation and its inverse before writes.
[Estate recovery](design/f5/bigip-estate-operations.md#apply-roll-forward-and-roll-back)

### BIG-IP target dialect

The reported TMOS release and build together with the driver surface and
API version. Native operation evidence is scoped to this combination. The
offline binding protocol has its own request version. A tmsh
read can travel over SSH or the iControl REST Bash utility.
[Target dialects](design/f5/bigip-registry-architecture.md#target-dialects-and-operation-evidence)

### BIG-IP graph snapshot

An immutable view of a BIG-IP configuration and its resolved references.
A pool link identifies the source object and property that names the
pool. The Python binding exposes typed views from SCF, UCS and recognised
QKView snapshots. A pool monitor policy retains its mode, monitor paths
and any minimum number of successful checks.
[Typed graph navigation](design/f5/bigip-registry-architecture.md#typed-graph-navigation)

### BIG-IP route catalog

The reference paths and templates available to the Rust iControl REST
driver, with vendor declarations and capture evidence per appliance
profile. A route can have different OPTIONS outcomes between profiles.
[Route catalog and managed reads](https://github.com/bitwisecook/bigip-control-rs/blob/main/wrapper/layers/rest-protocol.md#catalogued-v21-reads)

### BIG-IP managed mutation

A typed object or field change grounded in an observed configuration.
Its inverse describes the operation needed to restore the original value.
For ordered collections, an inverse can require replacing the entire list.
[Managed mutation planning](design/f5/bigip-managed-adapter.md#planning-object-and-relationship-mutations)

### BIG-IP archive driver

A read-only view of configuration recorded in an SCF, UCS or supported
QKView. It identifies the source by file digest and supplies historical
observations for estate preview.
[Archive preview](design/f5/bigip-estate-operations.md#preview-from-read-only-archives)

### iRule timing counters

Cumulative executions, failures and aborts together with the reported
minimum, average and maximum cycles for an iRule event. A count delta
between two samples can yield an execution rate when the appliance and
rule revision match. [Profiler metrics](design/f5/bigip-irule-profiler-v1.md#metrics-and-attribution)

### iRule trace frame

A recorded entry and its matching exit for an event, rule, VM or command.
The replay sequence uses input line numbers and preserves nesting. It
marks frames for which the capture contains no matched exit. Individual
opcode occurrences identify their capture line and enclosing frame.
[Trace reconstruction](design/f5/bigip-irule-profiler-v1.md#metrics-and-attribution)

### iRule branch attribution

Reconstruction of the branch targets taken by a captured handler. The
profiler matches its opcode records against the matching deployed
bytecode and reports branch shares for uniquely resolved event paths.
The Tcl-style listing labels jump arrows with their observed branch shares.
[Profiler attribution](design/f5/bigip-irule-profiler-v1.md#attribute-a-saved-trace-to-handler-bytecode)

### BIG-IP disassembly

An offset-ordered listing of a captured handler's VM
instructions and operands. The compiled command map links instructions to
half-open UTF-8 byte ranges in the captured Tcl handler. Linked ranges in a
local editor are tracked as text moves. An edited range still identifies
captured opcodes, whose metrics describe the captured revision.
[Profiler design](design/f5/bigip-irule-profiler-v1.md#disassemble-bytecode-and-navigate-to-source)

### BIG-IP connection legs

The client-side and server-side tuples of a BIG-IP connection. Each leg
reports cumulative bytes and packets in both directions.
[Connection evidence](design/f5/bigip-21-rest-api-roles.md#step-4-network-observations)

### BIG-IP endpoint

An IP or DNS host with an optional partition and folder prefix,
route domain and port. An omitted route domain or port is distinct
from explicit zero. [Managed object projections](design/f5/bigip-registry-architecture.md#managed-object-projections)

### Application traffic allocation

The planned split of traffic at a named ingress across downstream
deployments. A rollout stage records the expected allocation and desired
weights by scope. [Application rollouts](design/f5/bigip-application-rollouts.md)

### Estate journal

The encrypted record of a BIG-IP estate plan's intent, observations and
recovery state. The local coordinator store keeps claims for unresolved
plans across restarts. [Journal operation](design/f5/bigip-estate-operations.md#journal-operation-and-recovery)
