# CommandSpec fields

> Generated from the spec studio's schema — do not edit by hand.
> Regenerate with `UPDATE_REFERENCE=1 cargo test -p tcl-spec-studio --test it_2 reference_doc::`.

Every field of `CommandSpec` and `SubCommand`, grouped the way the [Spec Studio](https://bitwisecook.github.io/tcl-lsp/spec-studio/) groups its form. The same text sits behind the studio's **?** buttons. Impact tables — which fields drive which diagnostics, optimisations, and editor features — live in [README.md](README.md).

## Identity

What the command is called. The name is the anchor everything else hangs off — get it exactly as scripts type it, namespace and all.

### `name` — Command name

*command and subcommand* — Command name as written in Tcl — `for`, `dict`, `HTTP::header`.

The word a script calls the command by — exactly as it is typed in Tcl, including any namespace: `lappend`, `dict`, `HTTP::header`, `::mypkg::frobnicate`. For a namespaced command, use the fully qualified name without a leading `::`; the registry normalises a leading `::` at look-up time, so `::set` and `set` resolve to the same spec.

On a subcommand this is the subcommand word itself (`length` in `string length`).

### `alias_of` — Alias of

*command only* — The shipped builtin this pack command is — the only admissible source of a builtin identity for a pack command. Unset for every shipped command and every pack command that names no target.

The shipped builtin this pack command *is* — `lassign` for a `vendor::unpack` that behaves exactly like it. The only admissible source of a builtin identity for a pack command: a codegen stamp (`codegen_hook`, `inline_codegen_hook`, an intrinsic `semantic_operation`) survives only as the builtin this names carries it, and only in a bundled pack — anywhere else the load drops it with a warning. A site specialised on such a stamp records the builtin's identity, so the compiled code runs where the pack name is an alias of that builtin. Unset for a shipped command, or a pack command that claims no builtin identity.

### `runtime_backing` — Runtime backing

*command only* — How the command's behaviour reaches the runtime: `none`, `host-native`, `shipped-builtin ID`, `tcl-body {-package-source PATH ?-evaluate?}` or `tcl-body {-pack-text {TEXT} ?-evaluate?}`. Every shipped core command declares it; a command that declares nothing reads as `none` — nothing executes it.

How the command's behaviour reaches the runtime, from which code generation chooses the identity a compiled site records — never from the command's name. `shipped-builtin ID` is a builtin the runtime registers, known by its registry identity; `tcl-body {-package-source PATH}` is a Tcl body the package's own installed source supplies, and `tcl-body {-pack-text {TEXT}}` one carried in the pack (reported at load, because a library upgrade then diverges from it silently); `-evaluate` after either source is the author's assertion that the analyser may run the body to fold a call under the release it analyses for, and nothing is run whose author did not say so; `host-native` is a command the host registered natively, attested by a guard identity and never by a procedure definition; `none`, the default, says nothing executes it in the target runtime. A shipped command keeps its backing through any override.

## Availability

Where and when the command exists: which dialects ship it, which package must be required first, and the version that introduced, deprecated, or removed it. This group is what makes "unknown command", "needs Tcl 8.6", and "missing package require" accurate — for most third-party commands it is the highest-value group after the name and arity.

### `surface` — Surface

*command and subcommand* — Where the command exists, as the dialects its surface rows cover. Unset means everywhere.

Which Tcl worlds the command exists in — every dialect the picker lists, from the core releases through the F5, Tk, Expect, BPF and SpecTcl surfaces. A command only present from 8.5 onwards ticks 8.5 and every later release; one that is iRules-only ticks just F5 iRules. Leave the whole field unset for "every dialect".

This is what makes the same file lint differently as Tcl 8.4 versus 9.0: a command outside the active dialect is reported as unknown there.

### `safe_on_uninit` — Safe on uninitialised

*command and subcommand* — Dialects where the command safely initialises an uninitialised variable.

Whether the command may be handed a variable name that does not exist yet. `lappend v x` happily creates `v`; so does `append`. `incr` creates it in Tcl 8.5+ but errors in 8.4 — which is why this is a *set of dialects* rather than yes/no.

The compiler resolves this set for the active profile, stores the result in lowered IR, and W210 uses it for the command's own read-before-write. A VarWrite role still records the eventual definition. Without a concrete profile, lowering abstains and treats the operation as not safe.

### `required_package` — Required package

*command only* — Package that must be `require`d before the command is visible.

The package a script must `package require` before this command exists — `sqlite3` for the `sqlite3` command. Until the require is seen, the command is hidden from completion and its use draws the missing-import warning; after it, everything lights up. Leave unset for commands that are simply always there.

### `excluded_events` — Excluded iRules events

*command only* — iRules events the command is not valid in.

iRules only: event contexts where this command must not be used, by event name (`HTTP_REQUEST`, `CLIENT_ACCEPTED`, …). The validity check reports a use inside any listed event.

### `versioned_arg_values` — Versioned argument values

*command and subcommand* — Package-version gates for literal positional argument values.

Version gates for individual literal argument values — when one mode word appeared in (or left) a specific package release, like a persistence mode added mid-release-train. Indices count from after the command name at command level and from after the subcommand word at subcommand level. The value list itself lives under argument values; this adds the since/until per value.

### `tcllib_package` — Tcllib package

*command only* — Tcllib package providing the command, for per-document activation.

When the command comes from a tcllib module, the module name (`json`, `struct::list`). Works like the required package — the command activates for a document once the matching `package require` is seen — and also labels the command's origin in completion.

### `introduced_version` — Introduced in

*command and subcommand* — Dotted version of the owning package that introduced the command.

The version of the owning package (or of Tcl itself, for core commands) that first shipped the command — `8.5` for `dict`, `8.6` for `try`. Using the command under an older target dialect is then reported, which is how "this needs Tcl 8.6" warnings work.

The same three releases sit on everything a version can gate, not just the command: an option, a subcommand, a second-level subcommand, an invocation form, a side effect, an option conflict, and a single enumerable argument value each carry their own, edited in their own row.

### `deprecated_version` — Deprecated in

*command and subcommand* — First package version where the command still exists but should warn.

The first version of the owning package where the command still works but is discouraged. From this version on, uses draw a deprecation warning (and the replacement below, if named, is offered).

### `retired_version` — Retired in

*command and subcommand* — First package version without the command (exclusive upper bound).

The first version *without* the command — exclusive, so "retired: 9.0" means gone *in* 9.0, present in 8.6. Uses under a dialect at or past this version are reported as errors, not warnings.

### `deprecation_fix` — Deprecation quick-fix hook

*command and subcommand* — Registry-owned edit plan or contextual callback for replacing deprecated syntax.

The quick fix the editor offers on a deprecated call — typically "replace this word with the new spelling", with a safety level saying whether the replacement is semantically identical. Carried as an expression; name the replacement and whether arguments change in the issue notes.

An option row carries its own, so a renamed flag can offer the new spelling without the whole command being deprecated. A fix that is a registry callback rather than a replacement word cannot be written down here — the studio says so rather than dropping it.

### `warn_missing_import` — Warn on missing import

*command only* — Whether W120 fires when the command is used without a `package require`.

Whether using the command without its `package require` draws the missing-import warning. On by default when a required package is set; turn it off for commands an environment auto-loads — the Tk commands under `wish` are the classic case: present without any visible require.

### `is_namespace_exported` — Namespace exported

*command only* — Whether the source namespace exports the bare name.

Whether the owning namespace exports the bare name, so `namespace import` can bring it in — i.e. whether `string` alone can ever mean `::textutil::string`. Affects how unqualified uses resolve after an import.

## Arity and arguments

How many arguments the command takes and what each position means. Arity powers the wrong-number-of-arguments check; argument roles tell every tool which words are scripts, variable names, patterns, and channels — which is what makes highlighting, rename, and "unused variable" work through your command the way they work through `foreach`.

### `arity` — Arity

*command and subcommand* — Argument-count constraint, counted after the command name.

How many arguments the command accepts, counted **after** the command name — the same rule behind Tcl's own `wrong # args` error. `set varName ?value?` is min 1, max 2. A trailing `args` parameter means no maximum, so leave max unbounded. `incr x ?increment?` is 1 to 2; `list` is 0 to unbounded.

On a subcommand, count after the subcommand word instead: `string length string` is exactly 1. The step and extra-exact-count fields cover commands whose argument tail comes in pairs (`array set` style `name value` lists). Select positional operands to exclude options and their values using the declared option grammar; the default counts every argument.

### `arity_windows` — Arity windows

*command and subcommand* — Per-release signature shapes, for a command whose argument count changed across its owning package's releases. Empty unless it did; the plain arity is the fallback whenever no window covers the resolved floor.

Per-release signature shapes, for the rare command whose argument count changed between releases of the package that owns it. Leave empty unless it did — the plain arity above already describes a signature that never changed, and it stays the fallback whenever no window covers the document's resolved floor. Windows must not overlap, so consecutive ones are written closed: retire each where the next is introduced.

### `arg_roles` — Argument roles

*command and subcommand* — Static role per 0-based argument index, for fixed-layout commands.

What each argument position *is*, for commands whose layout never changes. Index 0 is the first word after the command name. `proc name args body` declares 0 = Name, 1 = ParamList, 2 = Body; `foreach varlist list body` declares 0 = LoopVarList, 2 = Body.

Roles are what make the editor light up a body argument as real code, treat `varName` arguments as variable reads and writes (so rename and "unused variable" work through them), and know a word is a pattern or a channel. See the Reference tab for every role. If the layout depends on the argument count or on option words, you need the argument-role resolver instead — say so in the issue you open, because resolvers are code.

### `arg_role_resolver_roles` — Resolver role capabilities

*command and subcommand* — Closed set of roles the dynamic resolver can emit when an invocation cannot be resolved precisely.

The complete set of roles the dynamic argument-role resolver can ever return. This is declarative even though the resolver itself is code. Consumers use it when substitutions or expansions hide the exact argument values, so omitting a possible role can suppress analysis while adding an impossible role makes analysis needlessly conservative. A command whose clause grammar replaced its resolver keeps this as the closed set the grammar's walk emits.

### `clause_grammar` — Clause grammar

*command and subcommand* — The word grammar of a clause chain (`if`/`elseif`/`else`, `try`/`on`/`trap`/`finally`, a loop's fixtures and body): where each keyword, condition, script and binder sits, and when each body runs. Its walk answers the argument roles and the chain's structural defect.

The word grammar of a clause chain, as data: `if`'s `elseif`/`else` chain, `try`'s handlers, a loop's fixtures and body. The registry walks every call against it once, and that one walk answers where each keyword, condition and script sits (the argument roles), which clause runs when (each row's timing), and the chain's first structural defect (what `if`'s E004 reports).

A keyword is compared only where a clause could start and at a `?noise?` slot; every other slot is filled positionally, so `if else {a}` is a well-formed `if` whose condition is the bareword `else`. `try` in the DSL:

```
clause_grammar {
    head {Body} -timing protected
    repeated on   {Pattern LoopVarList Body} -timing selected -pattern completion-code
    repeated trap {Pattern LoopVarList Body} -timing selected -pattern error-code-prefix
    tail finally  {Body} -timing always
    fallthrough_body -
    selection first-match
}
```

A slot is a role name, `?word?` for a noise word, or `{ROLE optional}`; `group N` cites the `repeat` layout a loop's binder groups follow. The form shows the rows read-only.

### `arg_presentation` — Argument presentation

*command and subcommand* — Formatter layout override per 0-based argument index; body arguments are block-expanded unless declared inline.

How the formatter lays an argument out, when that differs from the default. Body arguments normally expand onto their own indented lines (the way everyone writes a `while` body); `InlineScript` keeps one on the command line instead — the way `for {set i 0} {$i < 3} {incr i} { … }` keeps its start and next scripts inline while only the body expands.

Only declare the exceptions; an empty map means "format every body as a block", which is right for almost every command.

### `arg_domains` — Argument integer domains

*command and subcommand* — Measured integer domain per 0-based argument index: a value outside it is refused or mishandled (a negative length, offset or port).

The integer values an argument accepts, where the command measurably refuses or mishandles the rest — a negative length, offset or port. `{Range 0 max}` is non-negative, `Port` is 0..65535. W156 reports a value `binary scan` or `scan` stored as a signed integer reaching a non-negative domain.

Only declare a domain the command's behaviour has been measured to need.

### `command_prefixes` — Command-prefix positions

*command and subcommand* — Argument indices carrying a callback command prefix, with the arity appended to it.

Argument positions that carry a *callback* — a command prefix the command will invoke later with extra arguments appended, like `lsort -command cmp` calling `cmp a b` or `trace add variable x write cb` calling `cb name1 name2 op`. Declare the position and how many arguments get appended, and the tools can check the callback procedure actually accepts them.

A callback is a *reference* to code, not code itself — that is why it is not simply a Body role.

### `assigns_variable_at` — Assigns variable at

*command only* — Legacy shorthand: the single argument index naming a variable the command writes.

The one argument position naming a variable the command writes — 0 for `set varName value`. This is the older, simpler cousin of a VarWrite argument role; prefer declaring the role, but either works, and for a one-target command they mean the same thing.

What it buys: the written variable counts as *defined* afterwards, so "used before set" stays quiet, and rename reaches the name.

### `body_arg_implicit_args` — Body implicit arguments

*command and subcommand* — Runtime-supplied positional arguments the body's first command receives.

For callback-style bodies whose first command receives extra positional arguments supplied by the runtime when it invokes the body. Rare; leave at 0 unless the command's documentation spells such arguments out.

## Types

What kind of values flow in and out: the return type, per-argument expectations, and how written variables are typed. Everything here feeds type inference and the shimmering / wrong-type warnings. All optional — unset means "unknown", never "wrong".

### `return_type` — Return type

*command and subcommand* — The intrep of the value `[cmd …]` yields.

The kind of value `[cmd …]` produces: string, integer, double, boolean, list, dict, byte array, object handle, or channel. `llength` returns Int; `lrange` returns List; `open` returns Channel. This feeds type inference — `set n [llength $l]` makes `$n` an integer downstream — and the warnings about treating a list as a string.

Leave unset when the type varies and no single answer is honest.

### `var_write_typing` — Variable-write typing

*command and subcommand* — How the command types the variables it writes, when that differs from its return value.

What type the variables the command *writes* receive, when that is not the same as what the command *returns*. `lassign` returns the leftover list but writes list *elements*; `scan` and `regexp` return a count but write parsed pieces; `gets chan line` returns a character count but writes the line into `line`.

`ReturnValue` (the default) says the written variable holds the return value. `Fixed` names one type for the written variable regardless of the return. `Destructured` says the pieces cannot be typed statically. Getting this right avoids false "wrong type" warnings on the written variables.

### `variable_write_min_args` — Variable-write argument floor

*command only* — Minimum post-head argument count at which the command can write a variable; unset makes no claim beyond its role descriptors.

The minimum number of words after the command name at which any invocation can write a variable. This is a necessary-condition proof for variable-layout commands such as `regexp` and `regsub`, not the command's general arity. Leave it unset unless every shorter invocation is guaranteed not to have a variable-write target.

### `return_type_hook` — Return-type hook

*command only* — Algorithm that types a call whose result shape moves with the call.

Names the algorithm that types a call whose result *kind* depends on how the command was called — `regexp` counts matches but `regexp -inline` returns the matched substrings instead, and `regsub` returns a replacement count until its `varName` is omitted and it returns the substituted string instead. The rule is a program rather than a table because the switches interact: `lsearch -inline` beats `-subindices`. An algorithm names a type only where the intrep is guaranteed and answers "unknown" otherwise, so some forms stay untyped even though their documented result is a list. Pick an existing hook only if it really describes this command; a new one needs an arm in `tcl_registry::return_type`. Leave it unset unless the result shape really moves — a wrong type here is worse than none.

### `return_elements` — Return elements

*command and subcommand* — How the result relates to container element structure.

How the result relates to its arguments *as a container* — for example, `list a b c` returns a list whose elements are exactly the arguments, and `lindex $l 0` returns an *element of* its list argument. Declaring it lets the analysis track values through list packing and unpacking. Expression-valued; when in doubt leave it unset and mention the relationship in the issue notes.

### `var_elements_effect` — Variable element effect

*command and subcommand* — How the command evolves the container elements of the variable it writes in place.

How the command reshapes the container inside the variable it writes, in place: `lappend v x y` appends list elements, `dict set v k val` sets one dict value, `lpop v` removes one. This keeps element-level tracking alive across in-place edits instead of giving up on the whole variable. Expression-valued; describe the effect in words if unsure.

### `representation_effect` — Representation effect

*command and subcommand* — Effect on Tcl's dual string/internal representation or shared-object storage.

Tcl values carry both a string form and a cached internal form (list, dict, integer …), and some commands convert or copy between them — the "shimmering" a Tcl developer knows from performance work. This field records such an effect (for example copy-on-write on a shared list) so the performance lints can see it. Rarely needed; safe to leave unset.

### `arg_types` — Argument type hints

*command and subcommand* — Expected intrep, shimmer risk, and transparent source types per argument index.

The value type each argument position expects — the input-side mirror of the return type. `lindex list index` expects a List at 0 and an index at 1; `incr` expects an integer variable. Drives "this argument will shimmer" and type-mismatch warnings.

Only declare positions where the expectation is firm; a generic "any value" position is better left out.

### `inferred_storage_type` — Inferred storage type

*command and subcommand* — The container kind the target variable is inferred to hold.

The container kind the command's target variable ends up holding: `array set` makes an array, `lappend` a list, `dict set` a dict. Downstream reads of that variable are then understood — and mixing kinds (using a dict variable as an array) is flagged.

## Subcommands

For ensemble commands (`string length`, `dict get`): one entry per operation word, each a small spec of its own. Indices inside a subcommand are counted after the subcommand word. Unique-prefix abbreviation is handled automatically — declare full names only.

### `subcommands` — Subcommands

*command only* — Ensemble subcommands, each a self-contained metadata bundle.

For ensemble commands — one word selects an operation, as in `string length`, `dict get`, `info exists`. Each subcommand is a small spec of its own: its arity, argument roles, options, return type, and documentation, all counted after the subcommand word.

Declare every subcommand the real command has, even thinly: an undeclared word gets flagged as an unknown subcommand (unless you allow unknowns below), and a declared one gets completion and its own arity check. Unique-prefix abbreviations (`string le` for `string length`) are handled for you — declare full names only.

### `allow_unknown_subcommands` — Allow unknown subcommands

*command only* — Accept a subcommand word that is not declared, without a W001 warning.

Turn this on when users can legitimately extend the command with their own subcommand words — `namespace ensemble` ensembles that scripts add to, or an object system whose methods are user-defined. It suppresses the "unknown subcommand" warning for words you did not declare, while keeping everything you *did* declare fully checked.

### `prefix_matching` — Prefix matching

*command and subcommand* — Whether this command's keyword tables accept unique-prefix abbreviations (`Tcl_GetIndexFromObj`) or only exact spellings.

Real Tcl resolves any unique prefix of a keyword — `string le` is `string length`, `lsort -uni` is `-unique`. That is the default here too. Set Strict for commands that demand exact spellings (the C API's `TCL_INDEX_STRICT` mode), where an abbreviation is an error, not a shorthand.

### `default_form_first_word` — Default-form first word

*command only* — The value shape a non-subcommand first word may take (`after 200 …`).

For commands where a first word that is *not* a subcommand selects a default behaviour instead of being an error. The registry's example is `after`: `after 200 script` — an integer first word means "delay", not an unknown subcommand. Declaring the accepted shape stops the false warning.

### `creates_instance_at` — Creates instance at

*command only* — Argument index naming an object command of this spec's own object class.

The argument position that names an object command of this spec's own class — the `Foo` in `oo::class create Foo`. After the call, `Foo` is a known command dispatching this class's methods.

### `defines_command_at` — Defines command at

*command and subcommand* — Argument index whose literal value becomes a callable command name.

The argument position whose *literal* value becomes a callable command once the call runs — the `NAME` of `coroutine NAME cmd …`, or (on the subcommand) `interp create name`. Later calls to that name stop being "unknown command". Dynamic words at the position are simply not recorded — no guessing.

### `implementation_namespace` — Implementation namespace

*command only* — Namespace the ensemble's subcommands are also individually callable under.

For ensembles whose subcommands are also reachable as plain commands in a namespace — `::tcl::string::length` behind `string length`. Naming the namespace makes both spellings resolve to the same spec.

### `sub_subcommands` — Second-level subcommands

*subcommand only* — Operations selected by the word after this subcommand (`info object <op>`), each with its own release window.

A third level of keywords — operations selected by the word *after* this subcommand, as in `info object isa`. Deliberately lighter than a full subcommand: each carries its name, a one-line detail, a synopsis, and an optional dialect gate and positional option prefix — enough for highlighting, hover, and completion. Arity stays on the owning subcommand. `option_prefix_words` counts required data words after the nested selector before its own option table; `configure` consumes a command name there. An operation may also carry its own **option table**, and should whenever the operations disagree about which options exist: `namespace ensemble create` takes `-command`, `configure` takes `-namespace`, and each rejects the other's. A table here replaces the subcommand's for that operation rather than adding to it. Leaving it unset inherits the subcommand's table; setting it to an *empty* table says the operation takes no options at all, which is a different claim — `namespace ensemble exists` needs the second, or it is offered flags that are not options there.

## Documentation

What the editor shows humans: hover text, synopsis lines, and completion details. Nothing here changes a diagnostic — it is the safest group to fill in generously, and the one users see most.

### `hover` — Hover documentation

*command and subcommand* — Summary, synopsis lines, prose, source, examples, and return value.

What the editor shows when the pointer rests on the command: a one-line summary, the synopsis line(s) as the man page writes them (`lappend varName ?value …?`), a short prose description, where the command comes from, an example call, and what it returns.

Write the summary like the first line of a man page — one sentence, present tense. This is pure documentation: nothing here changes any diagnostic, so it is the easiest high-value field to fill in.

### `documentation_examples` — Annotated examples

*command only* — Worked examples whose notes point at exact text on each line, checked like the built-in examples.

Worked examples that point at the exact text they explain. Each has its `code`, an optional `carrier` (the line and text of the command that owns the fact) and ordered `note`s (line, text, what happens there). In a pack it is an `example` block inside `hover` whose first row is `code`:

`example {
    code {set n [llength $items]}
    carrier 0 llength
    note 0 {$items} {supplies the list}
    note 0 llength {returns the count}
}`

Lines count from 0, and every note's text must appear on its line or the example is refused. Notes run in execution order, so the same checks that guard the built-in examples apply. A plain `example {…}` with no `code` row stays ordinary hover text.

### `forms` — Invocation forms

*command only* — Documented synopsis and getter/setter classification; does not select semantic routing.

The distinct documented ways the command can be called, each with a synopsis and kind — most usefully a read form and a write form: `$w cget -opt` versus `$w configure -opt value`, or `testConstraint NAME` (getter) versus `testConstraint NAME value` (setter). These rows document what users see in hover and reference output; they do not select an invocation or change arity, traits, effects, taint, or purity. Use `command_forms` when one call shape needs different executable semantics.

A form may also be limited to a dialect or package lifecycle. Those facts are preserved when the Studio opens an existing spec; set them in the source or SpecTcl until the form editor exposes availability controls.

### `detail` — Detail

*subcommand only* — Short description for the completion list.

A few words for the completion list — what shows next to the subcommand name in the picker. `string length` says "the number of characters". Keep it under a dozen words; the hover carries the long version.

### `synopsis` — Synopsis

*subcommand only* — Invocation synopsis.

The usage line for this subcommand as a man page would write it: `string length string`, `dict get dictionary ?key …?`. Shown in completion and hover, and worth writing even when nothing else is filled in.

## Options and values

The command's `-flag` switches and the literal values specific argument positions accept. Declared options get completion, spelling checks, and flag-versus-value highlighting; declared values get completion, and can be closed into an "only these" set.

### `option_prefix_words` — Positional prefix words

*command and subcommand* — Fixed positional words before the selected invocation's option run.

How many fixed positional words come before the option run. `mime::getbody token ?-decode? …` takes one: the token is never an option, and option scanning starts after it. Zero, the default, means options come first.

### `closed_value_args` — Closed value arguments

*command and subcommand* — Argument indices whose declared values are an exhaustive legal set (W127).

Argument positions whose legal values are *exactly* the ones declared under argument values — a closed set, like an enum. A value outside the set is then a diagnostic, not just a missing completion. Only close a position when the real command genuinely accepts nothing else.

### `arg_values_accept_prefix` — Values accept a prefix

*command and subcommand* — Whether a closed value is accepted as a unique prefix rather than an exact match.

Whether closed argument values accept unique prefixes rather than requiring exact spellings — `persist add u` for `uie`. The same key sets the policy on a command and on a subcommand; off means exact spellings only. It is independent of option and subcommand prefix matching.

### `options` — Options

*command and subcommand* — Declared option flags, their values, roles, and dialect gates.

The command's `-flag` switches, each with whether it takes a value (`-nocase` takes none; `-index i` takes one), what role and type the value has, which dialects have the flag, and a one-line description for completion. Declare `--` here too if the command accepts it as an end-of-options marker — that is what enables the "put `--` before a dynamic value" safety warning.

Declared options get completion, spelling checks, and correct highlighting of flag-versus-value; undeclared ones are reported as unknown.

### `option_relations` — Option relations

*command and subcommand* — Registry-declared relations between this command's options and arguments (E-R14) — mutual exclusion, directional requires, requires-one-of, and forbids, each checked natively with no VM entry.

What this command's options and arguments require of one another. Four relations, and the checker evaluates every one of them natively — no script runs, whatever the document does. `option_conflict {-glob -regexp}` is the symmetric "not together"; `option_requires -command {-channel}` is the directional one (`bibtex::parse`'s `-command` is a channel callback and is useless without `-channel`); `option_requires_one_of {} {-channel {arg 0}}` says a call must supply at least one of a set, subject optional; and `option_forbids {-order in} {{-type bfs}}` is the asymmetric exclusion (`struct::tree walk` rejects an in-order breadth-first walk). A term is an option (`-channel`), an option carrying a value (`{-type bfs}`), a positional argument (`{arg 0}`), or a positional carrying a value (`{arg 1 text}`). Absence is only ever proven on a call the analyser could read to its end, so a `{*}$opts` call abstains instead of accusing.

### `option_effect_families` — Option-effect families

*command and subcommand* — The families this command's option effects cite — where each axis starts and how two options of the family combine.

Where an option axis starts, and how two options over it combine. An option row may declare what its presence does to the call — turn a substitution kind or a pattern language on or off, fold case, pick a match mode, suppress a role, change the trailing-operand reservation, or end the option run — and every such effect names a family declared here. A family's base is where its axis values start (all on, all off, or one named value on) and its combine rule says whether its options accumulate (`subst`'s switches) or the last one decides (`lsearch`'s match styles). Two families over the same axis value are alternatives: a call using both cannot be read, and the error itself is an option relation. The pack spelling arrives with the option-row `-effect` flag.

### `option_placement` — Option placement

*command and subcommand* — Where this invocation's declared options may appear: a leading run that stops at the first non-option word (every core Tcl command), or anywhere between the positional words up to an explicit `--` (`http::geturl`).

Where this command's declared options may be found. `Leading` — the default, and what every core Tcl command does — stops option parsing at the first word that is not a declared option, so a later `-`-looking word is a positional. `Anywhere` keeps recognising options between the positional words up to an explicit `--`, which is the shape of a script-level parser that loops `foreach {flag value} $args` after taking its fixed arguments (`http::geturl`). Getting this wrong invents option relations the interpreter never applies.

### `reserved_trailing_words` — Reserved trailing words

*command and subcommand* — Trailing words C Tcl's own option scan never treats as option candidates.

How many words at the *end* of the call are never option candidates, matching how C Tcl scans options only up to a point. `lsearch ?options? list pattern` reserves the final 2: a pattern that happens to start with `-` is data there, not a flag.

### `arg_values` — Argument values

*command and subcommand* — Enumerable positional values per argument index, for completion; each carries its own Tcl floor and release window.

The completable values for specific argument positions — the mode words of `binary scan`, the event names for an iRules command, the subcommand-like keywords of a mode argument. Purely additive for completion and hover unless the position is also listed under closed value arguments, which upgrades it to "only these".

### `pattern_type` — Pattern type

*command and subcommand* — The pattern language the command's pattern argument uses.

Which pattern language the command's Pattern argument speaks: glob (`string match`, `lsearch` default) or regular expression (`regexp`, `regsub`, `lsearch -regexp`). The pattern is then checked and highlighted in the right language — a `*` means something very different in each.

### `pattern_arg_resolver` — Pattern-argument resolver

*command only* — Native hook selecting pattern positions and languages for a concrete call.

A native hook that selects the Pattern argument positions and language for this particular call. Use it when options change the pattern grammar, such as `lsearch -regexp`; the Studio preserves the need for the hook but cannot recover a Rust function pointer from a loaded spec, so supply the expression.

### `format_string_type` — Format-string type

*command and subcommand* — The format-string language the command's format argument uses.

Which template mini-language the command's format argument uses: printf-style (`format`/`scan`), `clock format` fields, `binary` format/scan cursors, or `regsub` replacement backreferences. The template is then validated in the right language — `%b` is a fine clock field but means binary in printf.

### `min_abbrev` — Minimum abbreviation

*subcommand only* — Documented minimum abbreviation length for this subcommand's name, when longer than uniqueness alone requires. Unset = uniqueness only.

Unique-prefix abbreviation is computed automatically; this field is only for the rare subcommand whose *documented* minimum abbreviation is longer than uniqueness requires. Leave unset almost always.

### `max_leading_option_words` — Max leading option words

*subcommand only* — Cap on leading option words consumed; further option-shaped words are positional.

A cap on how many leading words the option scan will consume for this subcommand; anything past the cap is positional even if it starts with `-`. Matches commands whose C implementation stops looking for options after a fixed count.

### `OptionArg.taints_var_write` — External input link

*nested OptionArg field* — Whether this VarWrite option links a variable that external input can update.

Marks one variable-valued option as an external-input link. Use it when later user interaction can write the named variable, as with an editable entry or combobox `-textvariable`. Leave it off for display-only links such as a label's `-textvariable`. This taints the linked variable's SSA definition; it does not taint the widget command returned by its constructor. The option value must have `VarWrite` as its role or secondary role; the Studio hides this control for values that cannot write a variable.

### `OptionArg.variable_scope` — Variable scope

*nested OptionArg field* — Where an unqualified variable-name option value resolves.

Controls where a variable-valued option resolves an unqualified name. `CurrentFrame` is Tcl's ordinary rule: a name used inside a procedure denotes that procedure's local unless aliased. `Global` is for APIs such as Tk `-textvariable` and `-variable`, whose manuals explicitly link a global variable; `value` therefore denotes `::value` even when the widget is created inside a procedure. Set this only on a `VarRead` or `VarWrite` option value.

### `OptionArg.script_timing` — Script timing

*nested OptionArg field* — Whether this script option runs now or is stored for a later callback.

Separates *when* a script runs from `body_kind`, which says only which frame it uses. `SameInvocation` means the receiving command may evaluate the script before it returns, so an error or return can affect current control flow. `Deferred` means the command stores it for a later callback, as Tk does for `-command` and `-validatecommand`; `ReferenceOnly` means executable text is matched or queried but never invoked, as in `trace remove`. Neither can abort the receiving command or hide its definitions. Set this only on an executable option (`Body`, `LambdaLiteral`, or `CommandPrefix`).

### `OptionArg.callback_taint_inputs` — Callback external inputs

*nested OptionArg field* — User-controlled callback substitutions that must be treated as taint sources.

Lists only callback substitutions whose bytes are externally controlled. For Tk validation, `%P`, `%s`, and `%S` carry editable text; for key bindings, `%A` and `%K` carry the typed character or keysym. Do not declare widget paths, indices, validation actions, or reasons (`%W`, `%i`, `%d`, `%V`) here: those are framework metadata, not taint sources. The callback must be deferred; dynamic script construction remains intentionally unanalysed. In SpecTcl, write an option's `-callback-taint-inputs {%P %S}` or the positional `callback_taint_inputs {{INDEX {%A %K}}}` table.

## Behaviour

The command's behavioural traits — the facts every analysis reads instead of special-casing command names: does it evaluate code, alter control flow, run a loop body, mutate state, act as a language keyword? The Reference tab lists every trait with its meaning.

### `traits` — Traits

*command and subcommand* — Behavioural trait flags every consumer reads instead of naming the command.

Behavioural facts about the command, as a set of flags. Traits are how every analysis learns what a command *does* without anyone writing code: tick `EVALUATES_CODE` and body arguments are analysed as scripts; tick `CONTROL_FLOW` and unreachable-code checks understand it. Purity is not a trait: a call is pure where its side effects, world effects, completion and result stability are complete and closed, and an unknown domain never is. If you only fill in one thing beyond arity, make it the traits — most diagnostics key off them.

Open the Reference tab for the full list with a one-line meaning each. When no trait fits, leave them all off — an empty set is always safe, it just tells the tools less.

### `script_lookup_scope` — Executable lookup frame

*command and subcommand* — Invoking, global or triggering frame at executable entry; independent of timing, operand ownership and command table proof.

Which frame looks up command and variable names when an executable argument finally runs. `InvokingFrame` is the caller's — `lsort -command` resolves its comparator in the namespace that called `lsort`. `GlobalFrame` is `::` — `after` runs its script with `TCL_EVAL_GLOBAL`, so `after 100 tick` inside `namespace eval app` does not find `::app::tick`. `TriggerFrame` is the frame of the operation that fires a trace or `unknown` handler. Leave it unset when you do not know: that is the conservative answer. It says nothing about *when* the script runs; that is Script timing.

### `native_result` — Native result contract

*command and subcommand* — Native selected-cell/argument result dependency; requires actual implementation, observer and completion proofs.

The actual native handler's result value, identity and representation contract. Successful dispatch and all observer boundaries must be proved; a nominal return type alone does not establish this contract. Loadable packs cannot certify native implementation results.

### `source_index_bounds` — Source index bounds

*command and subcommand* — Conditional original index/container relationship; no native handler or current result.

Selects conditional bounds advice from the original index/container operands. Availability, aliases and original operand ownership remain separate; the descriptor proves no native handler, current value or successful result.

### `unsafe_command` — Unsafe command

*command only* — Allows context escalation in sandboxed dialects — drives IRULE2003.

Marks a command that escapes the sandbox in restricted dialects — in iRules, things that reach the underlying system. Drives the "unsafe command" security diagnostic there. Not related to Tcl's safe interpreters (that is the `SAFE_INTERP_HIDDEN` trait).

### `body_kind` — Body kind

*command and subcommand* — Whether body arguments run in the caller's frame or a separate context.

Whether a Body argument runs *in the caller's frame*, seeing and changing the caller's variables (`while`, `if`, `catch` — "Plain"), or in a separate context of its own (`proc` bodies, class definition bodies — "Structural"). Plain bodies join the surrounding data flow: a `set` inside them changes the enclosing scope. Structural bodies deliberately do not.

### `variable_receivers` — Variable receiver purposes

*command and subcommand* — Argv variable-name receiver positions and their combined or trace-subject naming purpose. Unset inherits; declared empty withdraws. This metadata grants no successful access, trace installation, compiler preparation or whole-array root-only interpretation.

Positions and selected naming purposes of argv variable names after the command or subcommand. Plain positions use combined root/index geometry; {index trace-subject} selects the trace name ingress first. A declared empty list withdraws the grammar; unset inherits it. This grants no trace installation, successful access, compiler local or live runtime cell.

### `successful_handler` — Native normal handler effects

*command and subcommand* — Audited normal transfer after actual native handler identity converges; does not license compiler selection or body execution. Excluded from pack-authored strong analysis.

Audited normal variable effects of a converged native implementation. Physical cell, alias, observer and output-order proofs remain required. This contract cannot select an opcode or license callback-body execution, and a loadable pack cannot certify it.

### `native_compilation` — Native compiler grammar

*command and subcommand* — Native compiler-hook syntax and script entry protocol; requires actual source compilation and implementation proofs.

Actual native compiler grammar and command selection timing. Stock implementation tokens, compilation entry, private ensemble members and compiler-hook dependencies must all be proved. Loadable declarations cannot certify these native implementation contracts.

### `procedure_definition` — Native procedure grammar

*command only* — Native definition argv, result and static-storage protocol; requires live native implementation proof.

Native procedure installation grammar, including Jim persistent static storage. This native implementation contract is excluded from pack-authored strong analysis.

### `body_execution` — Body execution contract

*command and subcommand* — Versioned evaluated-body grammar and completion contract; expansion also requires proved implementation and hook dependencies.

An evaluated-body grammar and completion contract. Script phases share semantic control flow only after live command implementation and optional-hook dependencies are proved. Package hook support is resolved independently of the Tcl core version.

### `body_interpreter` — Body interpreter

*command and subcommand* — Whether evaluated body arguments run in the current interpreter or one selected by an invocation argument.

Which Tcl interpreter owns evaluated Body arguments. `Current` is the normal case. `Argument` names the complete post-command argument index whose evaluated value selects another interpreter, as in `interp eval`. This is independent of body kind: interpreter ownership and stack-frame shape are separate axes.

### `channel_configuration` — Channel configuration

*command and subcommand* — Conditional original encoding/translation option relationship; no channel state or runtime acceptance.

The selected command or subcommand describes channel configuration. EncodingTranslation projects the original available encoding and translation value positions for source advice; it does not establish a channel, native handler or completed configuration.

### `byte_array_effect` — Byte-array effect

*command and subcommand* — How the command transforms a byte-array operand it derives its result from.

What happens when the command's operand is binary data (a byte array): passed through intact, silently coerced to a string (corrupting it), case-folded, re-encoded, or re-binarified. This powers the "binary data corrupted by string operation" check — Tcl's classic gotcha where `string tolower` quietly destroys bytes.

### `mutator` — Mutator

*subcommand only* — Mutates state.

The opposite declaration: this subcommand changes state — a variable, a table, the interpreter. `dict set` and `array unset` are mutators. A subcommand can be neither (unknown), but never both.

### `loop_list_header` — Loop-list header

*subcommand only* — A CFG header whose arguments are list expressions (`foreach` / `lmap`).

Marks the subcommand a loop header whose arguments include list expressions evaluated once before the body iterates — the `dict for` shape. Feeds loop analysis; leave off for anything that is not a loop.

### `creates_scope_alias` — Creates scope alias

*subcommand only* — Creates an upvar-like binding.

Marks the subcommand as creating an `upvar`-style alias: after it, one name is another variable in disguise (`namespace upvar` does this). Writes through the alias then count as writes to the real variable.

### `destructive` — Destructive

*subcommand only* — An irreversible operation (`file delete`).

An irreversible operation — `file delete`, a table purge. Feeds the "destructive operation" cautions and keeps such subcommands out of casually suggested quick fixes.

### `returns_path` — Returns a path

*subcommand only* — Returns a filesystem path.

The result is a filesystem path (`file join`, `file dirname`). Path-aware checks then follow the value — e.g. the path-taint colours that prove a user-influenced path stays inside a known root.

### `source_path_operation` — Source path operation

*subcommand only* — Conditional source path algebra; no runtime handler, current filename or filesystem fact.

A source path operation selected from the current authored schema and exact argument values. It describes conditional navigation advice, without proving a runtime handler, current filename or filesystem result.

### `source_configuration_reference` — Source configuration reference

*subcommand only* — Registry-owned source operand grammar for a conditional configuration-object reference.

Selects the registry-owned source grammar that locates a configuration-object operand. DataGroupComparison identifies a data-group reference after the comparison item and operator, including an explicit `--` separator. Selection may remain conditional when the item is computed. This metadata does not establish a native handler, an existing object or a successful comparison.

### `is_unescape` — Unescapes

*subcommand only* — Performs unescaping or decoding.

The subcommand *decodes* — URL-decoding, HTML-unescaping. In taint terms it undoes sanitisation: a value that was safe because it was encoded is dangerous again after this returns.

## Side effects

What state the command touches — variables, channels, files, network, logs, HTTP state — and how stable its result is across calls. This is what dead-code, ordering, and result-reuse reasoning stand on. Declaring nothing is safe but blinds those checks to your command.

### `completion` — Completion contract

*command and subcommand* — Possible Tcl completion codes and result/options payload obligations.

Which of Tcl's completion codes the command can finish with — normal return, `error`, `break`, `continue`, `return` — and what it promises about the result. `error` always raises; `break` only makes sense in a loop. This powers checks like "this `break` is outside any loop" and dead-code reasoning after a command that always raises.

### `completion_knowledge` — Completion completeness

*command and subcommand* — How completely the completion codes are known: unknown, partial (a lower bound), or complete for the release windows evidenced from the implementation.

How much of the completion contract is known. **Unknown** claims nothing, and the call may finish with any code. **Partial** says the codes listed can occur and others may. **Complete** says they are every code the implementation can finish with, for the release windows you evidenced from its source; a complete contract of `Ok` and `Error` only is one of the four facts purity is derived from.

```
completion {Ok Error} -complete {8.4 9.1}
```

### `command_table_effect` — Command-table effect

*command and subcommand* — How the command mutates the interpreter's command table.

Whether the command changes which commands *exist*: `proc` defines one, `rename` moves or deletes one, `interp alias` creates one under another name. Declaring it keeps "unknown command" honest after the call — a name created by your command stops being reported as undefined.

### `side_effects` — Side effects

*command and subcommand* — Structured declarations of the state the command reads and writes, each with its own release window.

What state the command touches, as structured reads and writes: variables, channels, files, the network, logs, HTTP headers, session tables, and so on — each with whether it reads, writes, or both, and (for iRules) which connection side. `puts` writes channel I/O; `file delete` writes filesystem state; `HTTP::header insert` writes HTTP headers on the current side.

This is the backbone of dead-code and ordering analysis: a command with no declared effects and no result being used looks removable. When a command does anything externally visible, say so here.

### `side_effects_knowledge` — Side-effect completeness

*command and subcommand* — How completely the side effects are known: unknown, partial (a lower bound), or complete for the release windows evidenced from the implementation.

How much of the side-effect list is known. **Unknown** claims nothing: an empty list is not a promise of no effects. **Partial** says the rows hold and there may be more. **Complete** says the rows are every effect the implementation has, for the release windows you evidenced from its source; only a complete, empty list lets the optimiser treat the call as effect-free.

```
side_effect FileIo -writes
effects -complete {8.4 9.1}
```

One release never vouches for another: a window outside the evidenced ones stays a lower bound.

### `world_effects` — World effects

*command and subcommand* — Target-neutral mutable-world footprint for common compiler analysis.

A compiler-oriented summary of the same idea as side effects: which broad domains of the running interpreter's world (variables, commands, namespaces, traces, channels …) the command reads, writes, or can call back into. Used by the optimiser to decide what survives across the call. Expression-valued; leave unset and the optimiser stays conservative.

### `world_effects_knowledge` — World-effect completeness

*command and subcommand* — How completely the world effects are known: unknown, partial (a lower bound), or complete for the release windows evidenced from the implementation.

How much of the world-effect footprint is known. **Unknown** claims nothing. **Partial** says the footprint holds and there may be more. **Complete** says it is the whole footprint for the release windows you evidenced from the implementation's source; a complete, effect-free footprint is one of the four facts purity is derived from.

```
world_effects -complete {8.4 9.1} none
```

The flags sit on the `world_effects` row itself, so the completeness travels with the row. One release never vouches for another.

### `state_transitions` — State transitions

*command and subcommand* — Target-neutral command, namespace, interpreter, trace, and alias transitions.

Declares precise identity changes the command performs on the Tcl world — a command coming into being, a namespace appearing, a trace being attached, a variable cell changing identity. Finer-grained than world effects; used by the most exacting optimiser proofs. Leave unset unless a maintainer asks for it.

### `state_transitions_knowledge` — State-transition completeness

*command and subcommand* — How completely the state transitions are known: unknown, partial (a lower bound), or complete for the release windows evidenced from the implementation.

How much of the state-transition footprint is known. **Unknown** claims nothing. **Partial** says the transitions listed happen and there may be more. **Complete** says they are all of them for the release windows you evidenced from the implementation's source.

```
state_transitions {} -complete {8.4 9.1}
```

The flags sit on the `state_transitions` row itself, so the completeness travels with the row. One release never vouches for another.

### `dispatch_dependencies` — Dispatch dependencies

*command and subcommand* — Mutable Tcl domains that must remain stable before specialisation.

What must stay *unchanged* for the registry's knowledge about this command to remain trustworthy at a call site — e.g. that nobody renamed or shadowed the command in between. Compiler-proof machinery; leave unset.

### `result_stability` — Result stability

*command and subcommand* — Whether repeated calls return the same value, or depend on mutable or volatile state.

Whether calling the command twice with the same arguments yields the same value. `string length` always does; `clock seconds` may not; `info commands` depends on what has been defined in the meantime. Effects say "changes nothing"; this says "same answer again" — `clock seconds` changes nothing, but its answer advances with the clock, so it is not pure: purity needs both, complete. The optimiser only reuses results it can prove stable.

### `result_stability_knowledge` — Result-stability completeness

*command and subcommand* — How completely the result stability is known: unknown, partial (stated), or complete for the release windows evidenced from the implementation.

How much the result-stability claim is known. **Unknown** claims nothing, and a repeated call may return anything. **Partial** says the claim was stated without evidence. **Complete** says it holds for the release windows you evidenced from the implementation's source; a complete `ReferentiallyTransparent` is one of the four facts purity is derived from.

```
result_stability ReferentiallyTransparent -complete {8.4 9.1}
```

## Compiler hooks

Named entry points into the compiler for commands that need special-cased lowering, bytecode, or analysis. Core Tcl commands use these; a third-party command spec almost never should — prefer expressing behaviour through roles, traits, and effects, which need no code.

### `semantic_operation` — Semantic operation

*command and subcommand* — Target-neutral operation identity selected before backend dispatch.

Names the abstract operation the command performs ("list length", "dict get") so the compiler backends can share one implementation across spellings. A closed vocabulary: `invoke` (the generic call every command falls back to), one of the registry's intrinsics, or one of its structured lowerings — SpecTcl writes it `semantic_operation Invoke`, `{Intrinsic ID}` or `{StructuredLowering ID}`. Only meaningful for commands the compiler executes; user packages leave it unset.

### `semantic_operation_windows` — Semantic operation windows

*command and subcommand* — Per-release semantic operations, for a command whose target-neutral operation differs across Tcl releases. Empty unless it does; the plain operation is the fallback where no window covers the primary release, and a point that does not settle the release dispatches plain.

Per-release semantic operations, for the rare command or subcommand whose operation differs between Tcl releases. SpecTcl writes one `semantic_operation SPELLING -introduced V ?-deprecated V? ?-retired V?` row per window, beside the plain row, which stays the operation for every release no window covers. Windows must not overlap. A point that does not settle the release — none pinned, or the whole ladder across a window's edge — selects nothing and the call is dispatched plain, never by a guess between windows. Bundled packs only: the stamp rejection rule treats a windowed stamp as it treats the plain one.

### `lowering_hook` — Lowering hook

*command and subcommand* — Per-command lowering specialisation in the compiler's dispatch table.

Compiler internals: picks a specialised translation of this command into the compiler's intermediate form (`if`, `foreach`, and friends have one). User packages leave this unset — the generic path handles any command.

### `codegen_hook` — Bytecode codegen hook

*command and subcommand* — Per-command TclVM bytecode emitter. Unset uses the generic invoke emitter.

Compiler internals: a specialised bytecode emitter for the Tcl VM, mirroring the commands C Tcl byte-compiles specially. Leave unset; the generic "invoke the command" path is always correct.

### `codegen_hook_windows` — Bytecode codegen hook windows

*command and subcommand* — Per-release bytecode emitters, for a command whose TclVM emitter differs across Tcl releases. Empty unless it does; the plain hook is the fallback where no window covers the primary release, and a point that does not settle the release dispatches plain.

Compiler internals: per-release bytecode emitters, for the rare command or subcommand whose Tcl VM emitter differs between Tcl releases. SpecTcl writes one `codegen_hook -native ID -introduced V ?-deprecated V? ?-retired V?` row per window, beside the plain row, which stays the emitter for every release no window covers. Windows must not overlap. A point that does not settle the release — none pinned, or the whole ladder across a window's edge — selects nothing and the call is dispatched plain, never by a guess between windows. Bundled packs only: the stamp rejection rule treats a windowed stamp as it treats the plain one.

### `inline_codegen_hook` — Inline codegen hook

*command and subcommand* — Emitter for the value-position and catch-body paths.

Compiler internals: the bytecode emitter used when the command sits in value position (`set x [llength $l]`) or in a catch body. Leave unset for user packages.

### `inline_codegen_hook_windows` — Inline codegen hook windows

*command and subcommand* — Per-release value-position emitters; the contract of the bytecode codegen hook windows.

Compiler internals: per-release value-position emitters, written as `inline_codegen_hook -native ID -introduced V ?-deprecated V? ?-retired V?` rows with the contract of the bytecode codegen hook windows.

### `bpf_op` — BPF-Tcl lowering descriptor

*command only* — Typed BPF-Tcl lowering descriptor; the BPF front-end dispatches on this, never on the command name.

Only for the BPF-Tcl dialect: how this command lowers to a BPF operation. Anything outside that dialect leaves it unset.

### `native_lowering` — Native lowering shape

*command only* — Which native code shape the executable-IR lowering gives this command; stamped beside the lowering hook or intrinsic it mirrors. Unset is the generic argv invocation.

Compiler internals: which native code shape the executable-IR lowering gives this command — a structural hook, a cell read-modify-write, an intrinsic, a fixed completion, a scope link, or a definition. It is stamped beside the lowering hook or intrinsic it mirrors; unset means the generic argv invocation through runtime dispatch.

### `native_lowering_windows` — Native lowering windows

*command only* — Per-release native lowering shapes; the contract of the bytecode codegen hook windows. A windowed shape is not a basis for a derived value-transfer specialisation.

Compiler internals: per-release native lowering shapes, with the contract of the bytecode codegen hook windows. Like the plain shape it has no SpecTcl spelling — a pack has nothing to say about the compiler's own native tier. A windowed shape is not a basis for a derived value-transfer specialisation, which reads the plain shape only.

### `semantics` — Value-transfer declaration

*command and subcommand* — The value-transfer specialisation declared at command scope — what an invocation computes, which storage it writes, and the route that computes it (below) — or an explicit abstention (`Declined`). Unset inherits, or derives from a descriptor stating the same operation. A shipped, compiled-in specialisation is nameable but not reconstructable, so it also reads unset here.

Compiler internals: the value-transfer specialisation the analyser asks about an invocation — what it computes, which variables it writes, and the evaluator route that computes it — or an explicit abstention. Unset inherits the enclosing scope's declaration, or derives one from a descriptor that states the same operation (a cell read-modify-write, a destroyed variable). A pack states it with three statements at command, subcommand, or per-form scope: `semantics { effects …; result -semantic T; stores …; iterate … }` for the structure this field holds, `evaluate …` for the route below, and `facts …` for the abstract transfer a pack may state but nothing reads yet (checked at load time, not carried here or anywhere else). Most commands leave all three unset.

### `analyser_hook` — Analyser hook

*command and subcommand* — Per-command handler family in the analyser's central dispatch.

Compiler internals: routes the command to a hand-written analyser family (`proc`, `foreach`, `package require`, …) for behaviour the declarative fields cannot express. The goal of this whole form is to make these unnecessary — fill in roles, traits, and effects first, and reach for a hook only when something still cannot be said.

### `constraints` — Option-relation escape hatch

*command and subcommand* — The rare E-R14 escape hatch, consulted only when every declarative option relation reported nothing. Prefer an `option_requires` / `option_forbids` / `option_requires_one_of` row: those are checked natively with no VM entry.

The rare escape hatch for an option relation no declarative row can express (E-R14). It is consulted **only** when the spec declares one and every `option_conflict` / `option_requires` / `option_requires_one_of` / `option_forbids` row already reported nothing — reach for a declarative row first, because those are checked natively with no VM entry. Declare `-inputs {invocation}` so the verdict is cached on the call's content.

### `literal_argument_validator` — Literal argument validator

*command and subcommand* — Registry callback for relationships and member sets within statically-known arguments.

A hook validating relationships *between* literal arguments that a per-position value list cannot express — "this mode word is only legal when that flag is present". Code, carried by reference; spell the rule out in the issue notes.

### `cfg_rewrite_name` — CFG rewrite name

*subcommand only* — Lowered command name for an ensemble subcommand the lowering pass rewrites.

Compiler internals: the plain command name this ensemble subcommand is rewritten to during lowering. Leave unset for user packages.

### `DeclaredSemantics.route` — Evaluation route

*nested DeclaredSemantics field* — How the declaration computes its answer: none, a shipped direct evaluator, the shared expression engine, or a declared implementation.

How the declared specialisation computes its answer: no evaluator (`evaluate none`), a shipped direct evaluator over the registry's own cores (`-direct ID`), the shared expression engine under a named language profile (`-expression tcl.expr` / `bpf.expr`), or a declared implementation (`-implementation ID -host bounded_tcl { … }`, or `-host wasm_extension { extension FILE PREFIX … }` for a compiled C extension's command, run on the thread's extension host and named by the artefact's content hash) — see the body box below for the bounded host's Tcl.

### `DeclaredSemantics.body` — Implementation body

*nested DeclaredSemantics field* — The declared implementation's Tcl body, run in the bounded host under its declared inputs and budget.

A declared implementation's Tcl body: the whitelisted commands of `docs/design/registry/spec-packs.md`'s sandboxed host, taking the declaration's inputs as parameters and answering with `fold VALUE`, `write TARGET VALUE`, or `preserve TARGET` — silence declines the whole answer. Only meaningful when the route above is a declared implementation.

## Taint and security

How attacker-influenced data flows through the command: whether it is a source (returns untrusted data), a sink (a dangerous place for untrusted data to arrive), or a sanitiser (adds a safety colour as data passes through). The colours are listed on the Reference tab. Only security-relevant commands need anything here.

### `callback_taint_inputs` — Callback external inputs

*command and subcommand* — User-controlled substitutions injected into deferred positional callback arguments.

Lists only callback substitutions whose bytes are externally controlled. For Tk validation, `%P`, `%s`, and `%S` carry editable text; for key bindings, `%A` and `%K` carry the typed character or keysym. Do not declare widget paths, indices, validation actions, or reasons (`%W`, `%i`, `%d`, `%V`) here: those are framework metadata, not taint sources. The callback must be deferred; dynamic script construction remains intentionally unanalysed. In SpecTcl, write an option's `-callback-taint-inputs {%P %S}` or the positional `callback_taint_inputs {{INDEX {%A %K}}}` table.

### `taint_knowledge` — Taint completeness

*command and subcommand* — How completely the taint facts are known: unknown, partial (the stated sources, sinks and transforms, and maybe more), or complete for the release windows evidenced from the implementation.

How much of the command's taint behaviour is known. **Unknown** claims nothing. **Partial** says the sources, sinks, transforms and callback inputs stated hold and there may be more; a row that states any of them is at least partial. **Complete** says they are all of them for the release windows you evidenced from the implementation's source, so a complete row stating none neither taints, sanitises nor sinks.

```
taint -complete {8.4 9.1}
```

One release never vouches for another.

### `taint_output_sink` — Output-sink code

*command and subcommand* — Diagnostic code emitted when tainted data reaches the output position (`T101`).

Marks the command as a place where attacker-influenced data becomes *output* — echoed into a page or response — and names the diagnostic to raise when tainted data reaches it (cross-site-scripting style). The value is the diagnostic code; leave unset for commands that are not output sinks. See the Reference tab's taint-colour section for how taint is tracked.

### `taint_output_sink_subcommands` — Output-sink subcommands

*command only* — Restricts the output sink to these subcommands. Empty means every invocation.

Restricts the output sink to specific subcommands — `respond`-like operations — so the rest of the ensemble stays clean. Empty means the sink applies to every invocation of the command.

### `taint_log_sink` — Log-sink code

*command only* — Log-injection sink diagnostic code (`IRULE3003`).

Like the output sink, but for log writes: tainted data reaching a log line is a log-injection finding (forged entries via embedded newlines). The value is the diagnostic code to raise.

### `taint_network_sink_args` — Network-sink arguments

*command only* — Argument indices taking a network address — SSRF sinks.

Argument positions that take a network destination (host, URL). Tainted data reaching one is a server-side request forgery finding — an attacker steering *where* the script connects.

### `taint_code_sink_args` — Code-sink arguments

*command only* — The specific slots where a tainted value reaches eval-style evaluation.

Argument positions where a value is evaluated as code. Tainted data reaching one is the classic injection: `eval $userInput`. Declaring the precise slots keeps the finding accurate on commands where only some arguments are executed.

### `taint_numeric_coercion` — Numeric-coercion operands

*command only* — Which argument words a call reads as numbers — a T100 numeric-coercion sink.

Which argument words a call reads as *numbers* — the subject of Tcl 9.1's `switch -integer`. Tainted data reaching one is not executed, but Tcl's numeric reading of it (`0x10` is 16, a non-number raises) can subvert the decision taken on it, the same hazard as a tainted operand of a braced `expr`. The shape names the option that turns coercion on, so other calls of the command stay quiet.

### `taint_interp_eval_subcommands` — Cross-interpreter eval subcommands

*command only* — Subcommands evaluating code in another interpreter (T105).

Subcommands that evaluate code in *another* interpreter (`interp eval` style). Tainted data reaching them raises the cross-interpreter evaluation finding.

### `taint_source` — Taint source colours

*command only* — Colour bits the return value carries when the command is a taint source.

Declares the command's *result* as attacker-influenced — the way `HTTP::header` or a socket read hands you data the client controls. The colours say what is known about the value beyond "tainted"; usually just `TAINTED`. Everything derived from a tainted value stays tainted until a sanitiser cleans it, and sinks report when raw taint reaches them.

### `taint_transform` — Taint transform colours

*command and subcommand* — Colour bits the command adds to a tainted value it returns.

Declares the command a *sanitiser* or encoder: the colours it adds to a value passing through. An HTML-escaper adds `HTML_ESCAPED`; `file join` adds path colours; a validator that proves "this is an IP address" adds `IP_ADDRESS`. A sink that requires a given colour then accepts the cleaned value — this is how "escaped before output" is recognised.

### `taint_transform_when` — Transform condition

*command and subcommand* — Argument-shape proof a call must pass before the transform colour is claimed.

For a command whose sanitising effect comes from the *literal it was given* rather than from the command itself: the argument-shape proof a call must pass before the transform colour is claimed. `string map` with a mapping that deletes CR and LF proves `CRLF_FREE`; the same command with any other mapping proves nothing, so the colour is claimed per call, not per command.

### `taint_double_encode_colour` — Double-encode colour

*command and subcommand* — Input colour whose presence means this command would double-encode (T106).

The colour that means the input is *already* encoded the way this command encodes. Feeding an HTML-escaped value through the HTML escaper again produces `&amp;amp;` — declaring the colour lets the double-encoding check catch exactly that.

### `taint_sink_safe_colour` — Sink-safe colour

*command only* — Colour that suppresses the dangerous-sink warning for this sink.

For a command that is a sink: the colour(s) that make a tainted value acceptable here. An output sink might accept `HTML_ESCAPED`; an exec sink might accept `SHELL_ATOM`. A tainted value carrying the required colour passes without a finding.

### `credential_options` — Credential options

*command only* — Option flags whose value carries a secret (W310).

Option flags whose value is a secret — `-password`, `-token`. A literal secret passed to one is reported as a hard-coded credential, and the value is treated as sensitive by anything that echoes code.

### `sensitive_headers` — Sensitive headers

*command and subcommand* — HTTP header names whose values are secrets.

HTTP header names whose values are secrets (`Authorization`, `Cookie`). Reads of these through this command are treated as sensitive data for the credential-handling checks.

### `setter_constraints` — Setter constraints

*command only* — Required argument prefixes on setter forms (IRULE3101).

iRules hardening: setter forms that must be called with a given literal argument prefix to be safe — the pattern behind "this header must be set with an explicit name, not a variable". Drives its own diagnostic; rarely needed outside the F5 command packs.

### `credential_arg` — Credential argument

*subcommand only* — Credential-value index, counted WITH the subcommand word at 0 (unlike every other subcommand index field) — `HTTP::header insert name value` declares 2.

The argument position whose value is a secret — a password or key handed to this specific subcommand. A literal there is a hard-coded credential finding.

Coordinate warning: unlike every other subcommand index field, the consumer counts the subcommand word itself as 0 — `HTTP::header insert name value` declares 2 for the value slot. Store the index verbatim; never re-base it.

## Deprecation and translation

The replacement story for ageing commands — what to use instead and whether the switch is a drop-in — plus the F5 XC translation mapping.

### `xc_translatable` — XC translatable

*command only* — Cross-compile translatability override. Unset uses the default rules.

F5 only: whether the iRules-to-XC translator can carry this command across. Unset follows the default rules; set it only to override them in either direction.

### `deprecated_replacement` — Deprecated replacement

*command only* — Replacement command name surfaced by the deprecation code action.

The command to use instead, shown in the deprecation warning and offered by the quick fix — the `lmap` to your deprecated mapping helper.

### `source_deprecation_advice` — Source deprecation advice

*command only* — Registry-owned source shape advice; original words support a review proposal, without a runtime equivalence claim.

Choose the typed source shape advice declared by this command. A consumer retains original argument words and proposes the replacement for review; the descriptor does not establish runtime equivalence.

### `deprecated_replacement_drop_in` — Replacement is drop-in

*command only* — Whether the replacement accepts the deprecated argument list unchanged.

Whether the replacement accepts the *same argument list* unchanged — if yes, the quick fix can rewrite calls automatically; if no, it only points at the replacement and leaves the arguments to the author.

## Advanced

Fields the studio carries as raw Rust expressions: function pointers and references to shared, named descriptors. You can see that a loaded command sets one, but not edit it structurally. When your command needs one, describe the behaviour in plain words in the issue notes — that description is exactly what a maintainer needs to write the few lines of Rust.

### `arg_role_resolver` — Argument-role resolver

*command and subcommand* — Callback assigning roles from the actual argument list; wins over `arg_roles`.

A hook for commands whose argument layout cannot be a fixed table — `if` (any number of `elseif` clauses), `switch` (options before the value), `set` (arg 0 is written with two words but only read with one). The hook inspects the actual call and assigns roles.

This is Rust code, so the studio can only carry a reference to it. If your command needs one, describe the layout rule in plain words in the issue notes — for example "the last argument is always the body; everything before it comes in `name value` pairs" — and a maintainer writes the few lines.

### `arg_role_count_resolver` — Cardinality argument-role resolver

*command and subcommand* — Callback assigning roles from exact evaluated argument count without reading values. Unknown expansion cardinality keeps roles incomplete.

A resolver that assigns argument roles from the number of words alone, never their values — `foreach` makes its last word the body and pairs the rest as variable lists and lists, so three words and five words get different layouts. When `{*}` hides how many words arrive, the roles stay incomplete rather than guessed.

This is Rust code; describe the counting rule in the issue notes and a maintainer writes it.

### `arg_role_layout_resolver` — Structured argument-layout resolver

*command and subcommand* — Callback assigning roles from structured argv and the selected available option table; unknown operand values remain unknown. Mutually exclusive with value/count callbacks.

A resolver that assigns argument roles from the call's structure and the selected option table — `dict filter` reads a pattern after `key` but a variable pair and a body after `script`. A word whose value is unknown stays unknown. It replaces the value and count resolvers: set only one of the three.

This is Rust code; describe the layout rule in the issue notes and a maintainer writes it.

### `repeated_args` — Repeated argument layouts

*command and subcommand* — Roles that recur at a fixed stride over the argument tail (`global a b c`, `variable n v n v`).

For argument tails that repeat a pattern without limit: `global a b c` (a variable name at every word), `variable n1 v1 n2 v2` (a name at every *other* word), `foreach v1 $l1 v2 $l2 {…}` (a pair pattern with the body excluded from the tail). Declared as a start index, a stride (1 = every word, 2 = every other), and how many trailing words to leave out.

This is what lets rename and highlighting reach *every* name in `global a b c`, not just the first.

### `frame_effect` — Frame effect

*command only* — How the command crosses stack frames: level word, frame-selected variable args, and caller-frame scripts.

For commands that reach into another stack frame the way `upvar`, `uplevel`, and `namespace upvar` do: which word is the `?level?`, which arguments are variables in the *other* frame, and which scripts run in the caller's frame. This is a named descriptor a maintainer attaches; describe the frame behaviour in your issue notes if your command has one (most do not).

### `clause_shape_check` — Clause-shape checker

*command only* — Validator for a clause chain whose shapes are not a single min..=max range.

A validator for commands whose legal shapes cannot be captured by a single min–max argument count. The escape hatch, not the mechanism: a chain a clause grammar can spell — `if`'s `elseif`/`else` rhythm is the canonical case — derives its defect from the grammar instead. This is code, so in the studio it is a reference; write the grammar as a `clause_grammar` block wherever the rows can say it.

### `command_prefix_resolver` — Command-prefix resolver

*command and subcommand* — Callback locating command-prefix positions that depend on the argument list.

The dynamic sibling of the command-prefix positions: a hook for when *which* word is the callback depends on the rest of the call (after options, say). Code, carried by reference — describe the rule in the issue notes.

### `script_timing_resolver` — Script-timing resolver

*command and subcommand* — Callback assigning SameInvocation, Deferred, or ReferenceOnly to executable positions from the actual argument list.

The dynamic sibling of per-option `script_timing`: use it when the same executable position runs now in one invocation shape but is stored in another, as with `send -async`. It emits an exact index plus `SameInvocation`, `Deferred`, or `ReferenceOnly`; the index must already be a `Body`, `LambdaLiteral`, or `CommandPrefix`. Silence leaves the option timing or command-level compatibility fallback in force. In SpecTcl the body calls `timing IDX SameInvocation|Deferred|ReferenceOnly`.

### `command_forms` — Invocation refinements

*command only* — Per-form overlays: arity, literal-prefix selection, and the traits, mutator status and effects one call shape replaces.

A per-form refinement for commands whose forms differ more deeply than a synopsis line can say. Alongside arity, roles and options, each form may replace the inherited `traits`, `mutator`, and `side_effects` facts. Replacement lets a query form remove a coarse parent mutation or callback classification instead of only adding more effects. A `selector` picks between overlapping-arity forms from known literal source words, with unique-prefix matching unless `-exact` says otherwise. The longest static selector wins when one selector extends another; substitutions and expansions abstain while a longer selector remains possible and retain the conservative parent facts.

SpecTcl authors these as `refine NAME { … }` blocks. The descriptor's native halves — the completion contract, dispatch proofs, and the literal-argument validator — stay Rust-only, and a form carrying one is reported rather than thinned. Use plain `forms` only when the difference is documentation-only.

### `const_fold` — Constant folder

*command and subcommand* — Compile-time folder returning the command's constant result.

A compile-time evaluator: when every argument is a literal, compute the result now — `string length abc` is always 3. This is code, carried by reference. If your command is a pure function of its arguments, saying so in the issue notes (with the source evidence that closes its effect domains) is what a maintainer needs.

### `const_fold_versioned` — Versioned constant folder

*command and subcommand* — Tcl-version-aware folder; takes priority over the plain folder.

The same as the constant folder, for commands whose literal result depends on the Tcl version being targeted (behaviour that changed between 8.x and 9.x). Takes priority over the plain folder when both are set.

### `tk_geometry` — Tk geometry manager

*command only* — Structured container, placement-form, and release semantics for a Tk geometry manager.

Declares how a Tk geometry manager chooses and owns its effective container. `Exclusive` managers such as `pack` and `grid` conflict when both claim one container; `Independent` managers such as `place` do not claim that exclusive ownership. Set the container option to `-in` when calls may redirect placement away from the widget's lexical parent. Static preview and TK1001 consume that target. Declare whether the default form places widgets, the placement subcommand (usually `configure`), and every subcommand that releases widgets (`forget`, plus `remove` for `grid`). Both consumers read the whole descriptor through the registry, so adding a manager needs no command-name branch in either consumer.

### `event_requires` — Event requirements

*command only* — Layer-based iRules event requirements used by the IRULE1001 validity check.

iRules only: what the surrounding event context must provide for this command to work — transport layer, profile, connection side. Feeds the "command not valid in this event" check. Named descriptor; describe the requirement in words in the issue notes.

### `event_requirement_forms` — Event requirement forms

*command only* — Argument-prefix-specific iRules event contracts that override the command-level requirements.

iRules only: overrides of the event requirements for specific argument spellings — when `CMD mode-a` is valid in different events than `CMD mode-b`. Named descriptor, like the event requirements themselves.

### `event_emits` — Event emissions

*command only* — The iRules events this command raises. The mirror of event_requires: that says where a command may be written, this says what running it starts.

iRules only: which events running this command can raise. The mirror of the event requirements — those say where the command may be *written*, this says what running it *starts*. Feeds cross-event reachability. Named descriptor; record whether the emission is definite, possible, or asynchronous.

### `event_emission_forms` — Event emission forms

*command only* — Argument-prefix-specific emissions that override the command-level one. A form declaring no events is a positive fact, not an absence.

iRules only: emissions for specific argument spellings, when `CMD mode-a` raises an event and `CMD mode-b` does not. A form declaring *no* events is a real answer, not a blank — it stops that spelling inheriting the command-level emission.

### `data_collection` — Data collection

*command only* — Registry descriptor for a collect, release, or payload operation.

iRules only: for the `collect`/`release`/payload family — which protocol, which action, when payload data is available, and how release behaves. Drives the collect/release pairing diagnostics and their quick fixes.

### `irules_source_flow` — iRules source flow

*command only* — Conditional source flow grammar for connection drops, DNS returns or event control. No handler, reached effect or body entry is granted.

iRules source warning grammar: possible connection drops and DNS returns require following guards; event-control operands identify an all-event guard. This is conditional source metadata, independent of dispatch, actual connection state and successful effects.

### `side_switch_target` — Side-switch target

*command only* — Connection-side context selected while evaluating this command's body.

iRules only: for commands whose body runs in the *other* side's context (`clientside { … }` / `serverside { … }`) — which side the body switches to. Side-sensitive commands inside the body are then checked against the right side.

### `event_handler_priority` — Event-handler priority

*command only* — Runtime default and implicit-priority policy for an event-handler command.

iRules only: for event-handler commands like `when` — the runtime's default priority (BIG-IP uses 500) and whether omitting an explicit priority is worth reporting.

### `irules_top_level_effect` — iRules top-level effect

*command only* — Stateful effect of an iRules declaration, such as the priority inherited by later handlers.

iRules only: declares a file-level command whose effect persists for later declarations. `priority N`, for example, changes the inherited priority of following `when` handlers until another priority declaration replaces it.

### `taint_sink_gate` — Taint-sink gate

*command only* — Predicate over the call's own flags deciding whether the sink applies.

A predicate deciding whether the sink applies to *this particular call*, based on the call's own flags — `subst -novariables` is a different risk than bare `subst`. Code, carried by reference; state the condition in the issue notes.

### `byte_array_payload` — Byte-array payload

*command only* — `<proto>::payload` layout for the S110 byte-array-corruption check.

F5 only: describes a `<proto>::payload`-style command's layout so the binary-data corruption check (string operations applied to raw payload bytes) knows where the bytes flow.

### `definition_body` — Definition-body grammar

*command only* — Body grammar for a class or type definer — a shipped grammar by name, or member rows that each state their effect — so the generic walker can recurse.

For commands that *define a class or type* with a body of member declarations — `oo::class create`, `snit::type`, `itcl::class`. The grammar lists the member keywords (`method`, `constructor`, `variable`, …), which words of each are the name, the parameter list, and the body, and what each member *declares* — its effect: a callable (a method, constructor or option handler, on the instances or the type, or a procedure in the definition's own namespace), a forward, state, a class relation, a visibility change, a retraction, a definition-time script, or configuration. Navigation, folding, highlighting and the class model all read it, with no code written.

A shipped grammar is picked by name (`tcloo`, `snit`, `itcl`, …). A package with its own definer spells the grammar out in its pack's `definition_body { … }` block — one `member` row per keyword, each with its `-effect` — and the form shows those rows.

### `manufacturer_methods` — Manufacturer methods

*command only* — Class-command methods that create an instance, including their name, body, and constructor-argument positions.

For class-like commands: which methods manufacture an instance (`new`, `create`), which argument (if any) names the instance command being created, and where constructor arguments start. This is how `oo::class create Foo` makes `Foo` a known command, and `set o [Foo new]` makes `$o` a known object.

### `case_list` — Case list

*command only* — The `{pattern body …}` clause list the command takes as its final braced word.

For commands taking a final braced `{pattern body pattern body …}` clause list — `switch`'s second form. The descriptor says how the pairs read, so each body is analysed as a script and each pattern in the right pattern language.

### `oo_context_facts` — TclOO context facts

*command only* — Keyword words whose value the enclosing TclOO method frame fixes, so the optimiser can fold them.

TclOO fine print: keyword words whose value is fixed by the enclosing method frame (`self`, the defining class), letting the optimiser fold them. Leave unset outside the TclOO core.

### `self_receiver_words` — TclOO self-receiver words

*command only* — Argument-0 closed words for which a bracketed `[cmd ?word?]` dispatch head denotes the current TclOO receiving object, same target as `my` (e.g. `self`'s `object`).

TclOO fine print: for introspection commands where one specific word's result is the current object itself — `[self] m` dispatching like `my m`. Lists the argument words for which that holds (`self`'s `object`).

### `object_class` — Object class

*command only* — Class metadata for a factory whose `new`/`create` returns a dispatchable handle.

Attaches class metadata to a factory command: the methods its instances answer to, superclasses for inherited resolution, and whether unknown methods are acceptable. With it, `$obj method args` gets method completion, arity checks, and option highlighting — the full treatment a built-in ensemble gets.

Plain data all the way down — the instance methods are ordinary subcommands — so a pack can author the whole thing: `object_class NAME ?-superclass {…}? ?-allow-unknown? { method NAME { … } }`, where each `method` body is the `subcommand` body grammar unchanged. The class NAME is not always the command name: a factory may manufacture a differently-named class.

### `defines_symbol` — Defines symbol

*command only* — Descriptor for an argument binding a name the document outline should list.

Marks a command that *names* something worth listing in the document outline — `tcltest::test` names a test case, `tcltest::testConstraint` a constraint. Says which argument is the name, which (if any) is a description, and the outline category. The named things then appear in outline and workspace-symbol search.

### `body_scope` — Body scope

*command only* — Extra commands available only inside the command's body argument.

Extra commands that exist only *inside* this command's body argument — a mini-vocabulary like snit's `install` inside a type body, or a report-writing DSL's directives. Keeps those words resolving inside the body without leaking them into the global namespace.

### `binds_handle` — Binds handle

*command only* — Which argument becomes an object handle, and which says its class.

Declares that a call makes a *variable* hold an object handle, and which word says the handle's class — the `set axis [::verticalAxis $win.a]` and `install axis using ::verticalAxis …` shapes. With it, the variable's later `$axis method …` calls resolve against the right class.

### `remote_method` — Remote method

*command only* — Cross-language RPC role: which word is the handle, which is the method name.

Declares that the command takes part in a *cross-language* RPC family: it either opens a handle onto a remote extension (`ILX::init PLUGIN EXTENSION`) or invokes a method that extension implements in another language (`ILX::call HANDLE ?-timeout ms? ?--? METHOD …`). Says which word carries the handle, where the method name sits — at a fixed index, or after the command's own leading options — and whether the call waits for a reply. With it, go-to-definition on the method word crosses into the Node.js `ILXServer.addMethod` registration that implements it.

### `context_gate` — Context gate

*command only* — Validity gate keyed on lexical or dispatch context rather than argument shape.

A validity rule keyed on *where* the call sits rather than what its arguments are — `return -code` spellings only valid inside a procedure, iRules commands only valid at the top level of an event. Code, carried by reference; describe the context rule in the issue notes.

### `subcommand_forms` — Invocation refinements

*subcommand only* — Per-form overlays matched after the subcommand word by arity and longest-static literal prefix.

Per-form refinement for this subcommand — the subcommand-level twin of `command_forms`, written the same way, as `refine NAME { … }`. A form may replace the parent row's `traits`, `mutator`, and `side_effects`, which is how one method can be a read at one arity and a mutation at another. Its optional `selector` also separates same-arity operation words without treating a computed word as literal, and the longest statically matched selector wins when selectors overlap.

### `ObjectClassSpec.method_prefix_matching` — Method prefix matching

*nested ObjectClassSpec field* — Whether this object's instance methods accept unique-prefix abbreviations.

Controls lookup in this object's instance-method table, independently of the command's own `prefix_matching`. `Strict` (the safe default) requires the complete method spelling. `Enabled` accepts a non-empty prefix only when it identifies exactly one declared method; an ambiguous prefix still abstains. Enable it only when the runtime's object dispatcher is documented or source-proven to accept unique prefixes, as Tk widget commands do.

### `TkGeometryManagerSpec.container_policy` — Container policy

*nested TkGeometryManagerSpec field* — Whether the geometry manager claims exclusive ownership of a container.

`Exclusive` claims propagation ownership of the effective container, so a different exclusive manager conflicts there; `Independent` positions widgets without making that claim.

### `TkGeometryManagerSpec.container_option` — Container option

*nested TkGeometryManagerSpec field* — Option whose value overrides the widget pathname's parent container.

The geometry option whose literal value replaces the widget pathname's parent as the effective container. Tk's built-in managers use `-in`; leave it unset only when the manager has no such redirection option.

### `TkGeometryManagerSpec.direct_form` — Direct placement form

*nested TkGeometryManagerSpec field* — Whether the manager's no-subcommand form places widgets.

Set when `manager widget ?options?` itself places widgets. Clear it for a manager that only places through a named subcommand.

### `TkGeometryManagerSpec.placement_subcommand` — Placement subcommand

*nested TkGeometryManagerSpec field* — Subcommand that places or reconfigures widgets.

The subcommand that places or reconfigures its widget arguments, such as `configure` for `pack`, `grid`, and `place`. Leave unset when none exists.

### `TkGeometryManagerSpec.release_subcommands` — Release subcommands

*nested TkGeometryManagerSpec field* — Subcommands that stop managing their widget arguments.

Every subcommand that stops managing its widget arguments. Order is descriptive; include both `forget` and `remove` when their persistence details differ but both release current placement.

## Vocabularies

The closed value sets the fields above draw from. The studio's Reference tab searches the same lists.

### Analyser hooks

Compiler internals: hand-written analyser families for commands whose behaviour the declarative fields cannot fully express (`proc`, `upvar`, `package require`, …). The declarative fields should always be tried first.

| Value | Meaning |
|---|---|
| `Proc` | proc |
| `OptProc` | argparse-style proc |
| `Apply` | apply |
| `Uplevel` | uplevel |
| `NamespaceEval` | namespace eval |
| `NamespaceEnsemble` | namespace ensemble |
| `NamespaceImport` | namespace import |
| `NamespaceExport` | namespace export |
| `NamespaceForget` | namespace forget |
| `NamespacePath` | namespace path |
| `NamespaceUnknown` | namespace unknown |
| `Foreach` | foreach |
| `Switch` | switch |
| `Catch` | catch |
| `DictWith` | dict with |
| `InterpAlias` | interp alias |
| `InterpEval` | interp eval |
| `InterpCreate` | interp create |
| `InterpDelete` | interp delete |
| `InterpHide` | interp hide |
| `InterpExpose` | interp expose |
| `Rename` | rename |
| `OoDefine` | oo::define |
| `OoObjdefine` | oo::objdefine |
| `PackageRequire` | package require |
| `PackageProvide` | package provide |
| `PackageIfneeded` | package ifneeded |
| `PackagePrefer` | package prefer |
| `Source` | source |
| `RegexPatternCapture` | regexp capture binding |
| `Load` | load |
| `ModulePathAdd` | Tcl module path addition |

### Appended arity

For callback command prefixes: how many arguments the command appends when it invokes the callback — exactly N, at least N, or unknown. The callback checker verifies the target procedure accepts them.

| Value | Meaning |
|---|---|
| `Exactly` | exactly N arguments are appended |
| `OneOf` | one count from a finite set is appended, and every count in it must be accepted |
| `AtLeast` | at least N arguments are appended |
| `Unknown` | indeterminate — no arity check |

### Argument presentation

Formatter layout preferences for body arguments: expanded onto indented lines (the default), or kept inline on the command's own line the way `for`'s start and next scripts are.

| Value | Meaning |
|---|---|
| `BlockScript` | expanded onto its own indented lines (the default for a body argument) |
| `InlineScript` | kept on the command's own line — `for`'s start / next scripts |

### Argument roles

What an argument position *is*. Roles are how the tools know `while`'s second word is a script, `set`'s first word names a variable, and `regexp`'s first word is a pattern — for your command exactly as for the built-ins. Body and Expr positions are analysed as code; VarWrite / VarRead positions join variable tracking (rename, unused, read-before-set); the rest refine highlighting, completion, and checks.

| Value | Meaning |
|---|---|
| `Body` | Tcl script body, recursed into by the analyser |
| `OpaqueScript` | script-shaped data that folds like a body and is never analysed |
| `Expr` | expr sub-language expression |
| `VarWrite` | names a variable the command writes |
| `VarRead` | names a variable the command reads |
| `VarCell` | names a cell another frame owns (`upvar`'s otherVar) |
| `LoopVarList` | loop variable list (foreach / lmap) |
| `ParamList` | procedure parameter list |
| `StaticVarList` | procedure static-variable list (`proc name args statics body`) |
| `Name` | symbolic name (proc, namespace, class) |
| `Pattern` | glob or regex pattern |
| `Option` | option flag word |
| `Value` | generic value — the default |
| `Subcommand` | ensemble subcommand keyword |
| `OptionTerminator` | the `--` end-of-options marker |
| `FormatString` | format template (format / puts style) |
| `ScanFormat` | scan conversion template |
| `Channel` | I/O channel handle |
| `Index` | list or string index expression |
| `Keyword` | fixed keyword word (`in`, `from`, `to`) |
| `CommandPrefix` | callback command prefix the command appends to |
| `CommandName` | names a command that must exist |
| `CommandNameProbe` | names a command that need not exist yet |
| `LambdaLiteral` | an `apply`-style lambda literal |
| `NamespaceName` | names a namespace (`namespace children ::ns`) |
| `Boolean` | consumed as a boolean (`Tcl_GetBoolean` spellings) |
| `NumericOrBoolean` | consumed as a number or a boolean (`-validate 0`/`yes`) |
| `Result` | becomes the command's own result (`return $w`) |

### Body kinds

Whether a script body runs in the caller's frame — seeing and changing the caller's variables, like `if` and `while` bodies — or in a separate definition context of its own, like a `proc` body. The first joins the surrounding data flow; the second deliberately does not.

| Value | Meaning |
|---|---|
| `Plain` | runs in the caller's frame — joins the enclosing data flow |
| `Structural` | runs in a separate definition / dispatch context — opts out of the enclosing data flow |

### Byte-array effects

What a command does to binary data: pass it through, silently coerce it to a string (Tcl's classic binary-corruption gotcha), case-fold it, re-encode it, or restore a byte-array representation. Drives the binary-data corruption check.

| Value | Meaning |
|---|---|
| `None` | no byte-array relationship |
| `Transparent` | passes bytes through unchanged |
| `Coerces` | forces the operand to a string, losing the byte array |
| `CaseFolds` | case-folds, which is lossy for binary data |
| `Encodes` | re-encodes the operand into a text representation |
| `Rebinarifies { value_arg: 0 }` | reinstalls a byte-array rep on the operand at the given index |

### Channel configuration

Conditional source option relationship vocabulary. Original values and current channel state remain independent.

| Value | Meaning |
|---|---|
| `EncodingTranslation` | original encoding and translation option values |

### Codegen hooks

Compiler internals: the named per-command bytecode emitters, mirroring what C Tcl byte-compiles specially. Third-party commands leave this unset.

| Value | Meaning |
|---|---|
| `Lassign` | lassign |
| `Llength` | llength |
| `Lrange` | lrange |
| `Linsert` | linsert |
| `Lset` | lset |
| `Dict` | dict |
| `Array` | array |
| `Namespace` | namespace |
| `Append` | append |
| `Lappend` | lappend |
| `Unset` | unset |
| `Tailcall` | tailcall |
| `Concat` | concat |
| `Global` | global |
| `Upvar` | upvar |
| `Uplevel` | uplevel |
| `Set` | set |
| `ArraySet` | array set |
| `ArrayUnset` | array unset |
| `Variable` | variable |
| `NamespaceUpvar` | namespace upvar |

### Command-table effects

Ways a command changes which commands exist: defining a procedure, renaming or deleting one, or creating an alias. Keeps "unknown command" honest after such calls.

| Value | Meaning |
|---|---|
| `DefinesProcedure` | defines a new procedure (`proc`) |
| `RenamesCommands` | moves or deletes a command (`rename`) |
| `CreatesAliases` | creates an alias (`interp alias`) |
| `CreatesCallerAliases` | creates a Jim caller-namespace alias (`alias`) |

### Connection sides

For iRules effects: which side of the proxied connection an effect touches — client, server, both, or connection-independent. Non-iRules commands use None.

| Value | Meaning |
|---|---|
| `None` | not iRules, or side-neutral |
| `Client` | client side |
| `Server` | server side |
| `Both` | both client and server sides |
| `Global` | connection-independent |

### Default-form first words

The value shapes a non-subcommand first word may take to select a command's default form — `after 200 …`, where an integer first word means a delay rather than an unknown subcommand.

| Value | Meaning |
|---|---|
| `Integer` | an integer first word selects the default form |
| `WindowPath` | a first word beginning with `.` (a window path) selects the default form |
| `GridContent` | a first word beginning with `.`, `x` or `^` selects the default form |

### Defined-symbol kinds

The outline categories a symbol-defining command can bind: test cases, test constraints, result matchers, and iRules event handlers. Symbols land in the document outline and workspace search.

| Value | Meaning |
|---|---|
| `Test` | a test case (`tcltest::test NAME …`) |
| `Constraint` | a named test constraint (`tcltest::testConstraint NAME`) |
| `Matcher` | a custom result matcher (`tcltest::customMatch MODE command`) |
| `Event` | an event handler named for its event (iRules `when EVENT { … }`) |

### Dialects

The Tcl worlds a spec can be scoped to: every core release the catalogue carries, alongside the tool dialects — the F5 surfaces, Tk, Expect, BPF, and the SpecTcl DSL itself. The list below is the whole vocabulary, labelled as the dialect catalogue labels it. A command's dialect set decides where it resolves; unset means everywhere.

The EDA shells are not on it: a vendor shell is a base Tcl release plus package-gated command libraries, so an EDA command is scoped by its `required_package`, not by a dialect of its own.

| Value | Meaning |
|---|---|
| `tcl8.4` | Tcl 8.4 |
| `tcl8.5` | Tcl 8.5 |
| `tcl8.6` | Tcl 8.6 |
| `tcl9.0` | Tcl 9.0 |
| `tcl9.1` | Tcl 9.1 |
| `f5-irules` | F5 iRules |
| `jim` | Jim Tcl |
| `f5-iapps` | F5 iApps |
| `tk` | Tk |
| `expect` | Expect |
| `bpf` | BPF |
| `f5-tmsh` | F5 tmsh Scripts |
| `f5-bigip` | F5 BIG-IP |
| `spectcl` | SpecTcl |
| `sslictcl` | SslicTcl |

### Executable lookup frames

Which frame supplies namespace lookup when an executable operand runs: current invoker, global interpreter or triggering operation. This is independent of timing and does not prove a future command table or callback reach.

| Value | Meaning |
|---|---|
| `InvokingFrame` | Current invoking frame when the executable argument runs |
| `GlobalFrame` | Global interpreter frame at a deferred callback entry |
| `TriggerFrame` | Frame of the operation that triggers an installed trace |

### Form kinds

Labels a documented invocation form as the default, a read-only getter, or a modifying setter. The label improves reference output; it does not select semantics. Use `command_forms` when forms need different arity, traits, purity, effects, or argument roles.

| Value | Meaning |
|---|---|
| `Default` | the default form |
| `Getter` | read-only getter form |
| `Setter` | modifying setter form |

### Format-string types

The template mini-languages a format argument can use: printf-style (`format` / `scan`), `clock format` fields, `binary` format/scan cursors, and `regsub` replacement templates. Validation follows the declared language.

| Value | Meaning |
|---|---|
| `Sprintf` | printf-style template (`format`, `scan`) |
| `Clock` | clock format / scan template |
| `Binary` | binary format / scan template |
| `Regsub` | regsub replacement template |

### Inline codegen hooks

Compiler internals: bytecode emitters for value-position (`set x [cmd …]`) and catch-body uses. Third-party commands leave this unset.

| Value | Meaning |
|---|---|
| `Expr` | expr |
| `Incr` | incr |
| `InfoExists` | info exists |
| `InfoLevel` | info level |
| `NamespaceCurrent` | namespace current |
| `NamespaceOrigin` | namespace origin name |
| `NamespaceCode` | namespace code literal-script |
| `InfoCommandsResolve` | info commands absolute literal |
| `String` | string |
| `Lindex` | lindex |
| `Lrange` | lrange |
| `Lreplace` | lreplace |
| `Linsert` | linsert |
| `Regexp` | regexp |
| `List` | list |
| `Array` | array |
| `DictGet` | dict get |
| `Catch` | catch |
| `Return` | return |
| `Error` | error |
| `Break` | break |
| `Continue` | continue |
| `Try` | try |
| `Yield` | yield |
| `YieldTo` | yieldto |
| `Set` | set |
| `StringIs` | string is |
| `StringMatch` | string match |
| `StringReplace` | string replace |
| `StringTrim` | string trim |
| `StringTrimLeft` | string trimleft |
| `StringTrimRight` | string trimright |

### Lowering hooks

Compiler internals: the named per-command translations into the compiler's intermediate form. Listed for completeness when browsing core specs — a third-party command leaves the field unset.

| Value | Meaning |
|---|---|
| `Expr` | expr |
| `Return` | return |
| `Set` | set |
| `Incr` | incr |
| `AppendOrLappend` | append / lappend |
| `Unset` | unset |
| `Global` | global |
| `Variable` | variable |
| `Upvar` | upvar |
| `Proc` | proc |
| `When` | iRules when |
| `NamespaceEval` | namespace eval |
| `If` | if |
| `Switch` | switch |
| `For` | for |
| `While` | while |
| `Foreach` | foreach |
| `Lmap` | lmap |
| `ForeachLine` | foreach-line reader idiom |
| `Catch` | catch |
| `Try` | try |
| `Dict` | dict |
| `Eval` | eval |
| `Uplevel` | uplevel |
| `Apply` | apply |
| `ArrayFor` | array for |

### Numeric-coercion shapes

Which argument words a call reads as numbers, so a tainted one is a T100 numeric-coercion sink. Each shape names the option that turns the coercion on — Tcl 9.1's `switch -integer` reads its subject as a wide integer, plain `switch` compares text — so only the calls that coerce are flagged.

| Value | Meaning |
|---|---|
| `IntegerModeOperands` | with `-integer`, the subject and inline patterns are wide integers (`switch -integer`) |

### Option arity

How many value words an option consumes: one (`-index i`) or a fixed count. Options that take no value are declared by leaving takes-value off instead.

| Value | Meaning |
|---|---|
| `One` | consumes one value word |
| `Fixed` | consumes a fixed number of value words |

### Option placement

Where a command's declared options may be found in its invocation. `Leading` is the default and what almost every core Tcl command does: its C option loop `break`s on the first word that is not a declared option, so an option-shaped word after that is a positional argument. `Anywhere` is the script-level shape — a parser that takes its fixed arguments and then loops `foreach {flag value} $args`, recognising options between positionals up to an explicit `--`. The option-relation checker reads this to find the options it judges; the wrong answer either misses a relation or invents one.

| Value | Meaning |
|---|---|
| `Leading` | option parsing stops at the first non-option word |
| `Anywhere` | options are recognised between positional words, up to `--` |

### Pattern types

The two pattern languages a Pattern argument can speak: glob (`string match`) and regular expressions (`regexp`). A `*` means something different in each, so the right label matters for validation and highlighting.

| Value | Meaning |
|---|---|
| `Glob` | glob pattern (`string match`, `lsearch -glob`) |
| `Regex` | regular expression (`regexp`, `regsub`) |

### Prefix matching

Whether a keyword table accepts any unique prefix (`string le` for `string length` — Tcl's normal behaviour) or only exact spellings (strict mode, matching `TCL_INDEX_STRICT`).

| Value | Meaning |
|---|---|
| `Enabled` | any unique prefix resolves (Tcl_GetIndexFromObj) |
| `Strict` | only the exact spelling resolves (TCL_INDEX_STRICT) |

### Return-type hooks

Compiler internals: the algorithm that types a call whose result *kind* moves with the call (`regexp -inline` returns the matched substrings where a bare `regexp` returns a match count). A hook rather than a declarative table because the switches interact — `lsearch -inline` beats `-subindices`. The static `return_type` should always be tried first.

| Value | Meaning |
|---|---|
| `Regexp` | regexp -inline / -about |
| `Lsearch` | lsearch -all / -inline / -subindices |
| `Regsub` | regsub with or without varName |
| `Scan` | scan inline or variable-writing |
| `Pid` | pid with or without fileId |

### Script timing

When a script-valued option is evaluated relative to the command that receives it. This is independent of scope: timing answers *when*; Body kind answers *which frame*. Use `Deferred` for stored callbacks, `ReferenceOnly` for executable text identified but not invoked, and `SameInvocation` for scripts the command may run before returning.

| Value | Meaning |
|---|---|
| `SameInvocation` | may run before the receiving invocation returns |
| `Deferred` | stored by the receiving invocation for a later callback |
| `ReferenceOnly` | identified for registration matching or lookup, but not invoked |

### Semantic operation

The target-neutral operation a command performs, as a closed vocabulary: `invoke` — the generic call every command falls back to — an intrinsic (`intrinsic list-length`, `intrinsic dict-get`, …), or a structured lowering (`structured-lowering expr`, …). The compiler backends share one implementation per operation across its spellings.

| Value | Meaning |
|---|---|
| `invoke` | generic Tcl argv invocation — the conservative fallback |
| `intrinsic list-assign` | the `list-assign` intrinsic |
| `intrinsic list-length` | the `list-length` intrinsic |
| `intrinsic list-index` | the `list-index` intrinsic |
| `intrinsic list-range` | the `list-range` intrinsic |
| `intrinsic list-replace` | the `list-replace` intrinsic |
| `intrinsic list-insert` | the `list-insert` intrinsic |
| `intrinsic list-set` | the `list-set` intrinsic |
| `intrinsic list-construct` | the `list-construct` intrinsic |
| `intrinsic dict-get` | the `dict-get` intrinsic |
| `intrinsic dict-set` | the `dict-set` intrinsic |
| `intrinsic dict-unset` | the `dict-unset` intrinsic |
| `intrinsic dict-incr` | the `dict-incr` intrinsic |
| `intrinsic dict-append` | the `dict-append` intrinsic |
| `intrinsic dict-list-append` | the `dict-list-append` intrinsic |
| `intrinsic string-index` | the `string-index` intrinsic |
| `intrinsic string-range` | the `string-range` intrinsic |
| `intrinsic string-equal` | the `string-equal` intrinsic |
| `intrinsic string-compare` | the `string-compare` intrinsic |
| `intrinsic string-replace` | the `string-replace` intrinsic |
| `intrinsic string-length` | the `string-length` intrinsic |
| `intrinsic string-is` | the `string-is` intrinsic |
| `intrinsic regexp` | the `regexp` intrinsic |
| `intrinsic info-exists` | the `info-exists` intrinsic |
| `intrinsic info-level` | the `info-level` intrinsic |
| `intrinsic info-commands-resolve` | the `info-commands-resolve` intrinsic |
| `intrinsic array-exists` | the `array-exists` intrinsic |
| `intrinsic array-names` | the `array-names` intrinsic |
| `intrinsic array-size` | the `array-size` intrinsic |
| `intrinsic concat` | the `concat` intrinsic |
| `intrinsic channel-write` | the `channel-write` intrinsic |
| `intrinsic procedure-noop` | the `procedure-noop` intrinsic |
| `intrinsic namespace-current` | the `namespace-current` intrinsic |
| `intrinsic namespace-origin` | the `namespace-origin` intrinsic |
| `intrinsic namespace-code` | the `namespace-code` intrinsic |
| `structured-lowering expr` | the `expr` structured-lowering |
| `structured-lowering return` | the `return` structured-lowering |
| `structured-lowering set` | the `set` structured-lowering |
| `structured-lowering incr` | the `incr` structured-lowering |
| `structured-lowering append-or-lappend` | the `append-or-lappend` structured-lowering |
| `structured-lowering unset` | the `unset` structured-lowering |
| `structured-lowering global` | the `global` structured-lowering |
| `structured-lowering variable` | the `variable` structured-lowering |
| `structured-lowering upvar` | the `upvar` structured-lowering |
| `structured-lowering proc` | the `proc` structured-lowering |
| `structured-lowering when` | the `when` structured-lowering |
| `structured-lowering namespace-eval` | the `namespace-eval` structured-lowering |
| `structured-lowering if` | the `if` structured-lowering |
| `structured-lowering switch` | the `switch` structured-lowering |
| `structured-lowering for` | the `for` structured-lowering |
| `structured-lowering while` | the `while` structured-lowering |
| `structured-lowering foreach` | the `foreach` structured-lowering |
| `structured-lowering lmap` | the `lmap` structured-lowering |
| `structured-lowering foreach-line` | the `foreach-line` structured-lowering |
| `structured-lowering catch` | the `catch` structured-lowering |
| `structured-lowering try` | the `try` structured-lowering |
| `structured-lowering dict` | the `dict` structured-lowering |
| `structured-lowering eval` | the `eval` structured-lowering |
| `structured-lowering uplevel` | the `uplevel` structured-lowering |
| `structured-lowering apply` | the `apply` structured-lowering |
| `structured-lowering array-for` | the `array-for` structured-lowering |

### Shipped definer grammar

The definition-body grammars the registry ships and a pack may name: `TclOO`'s class body (and its configurable variant), snit's type and widget bodies, and [incr Tcl]'s class body. Each lists its member keywords, where each member's name, parameter list and body sit, and what each member declares.

| Value | Meaning |
|---|---|
| `tcloo` | the shipped TclOo grammar (19 members) |
| `tcloo-abstract` | the shipped TclOo grammar (19 members) |
| `tcloo-configurable` | the shipped TclOo grammar (19 members) |
| `snit` | the shipped Snit grammar (15 members) |
| `snit-widget` | the shipped Snit grammar (15 members) |
| `clay` | the shipped Clay grammar (23 members) |
| `itcl` | the shipped Itcl grammar (10 members) |

### Side-effect targets

The kinds of state a structured side effect can read or write — from Tcl variables and channels through files, network, logs, and the whole F5 surface (HTTP state, tables, pools, SSL). Pick the closest target; `Unknown` exists for effects that fit nothing.

| Value | Meaning |
|---|---|
| `Variable` | Tcl variable read or write |
| `SessionTable` | session table entry |
| `PersistenceTable` | persistence record |
| `DataGroup` | data group / class lookup |
| `HttpHeader` | HTTP header read or write |
| `HttpBody` | HTTP payload / body |
| `HttpStatus` | HTTP status code |
| `HttpUri` | HTTP URI components |
| `HttpCookie` | HTTP cookie |
| `HttpMethod` | HTTP method |
| `Http2State` | HTTP/2 protocol state |
| `ResponseCommit` | commits or sends an HTTP response |
| `ConnectionControl` | drop / reject / discard / forward |
| `TcpState` | TCP connection state |
| `SslState` | SSL/TLS state |
| `UdpState` | UDP state |
| `PoolSelection` | pool selection |
| `NodeSelection` | node selection |
| `SnatSelection` | SNAT selection |
| `FileIo` | filesystem I/O |
| `NetworkIo` | network I/O |
| `LogIo` | logging output |
| `StreamProfile` | stream profile state |
| `DnsState` | DNS state |
| `ClassificationState` | classification state |
| `Dosl7State` | L7 DoS state |
| `FlowState` | flow state |
| `LsnState` | LSN state |
| `FtpState` | FTP state |
| `IcapState` | ICAP state |
| `MessageState` | message-routing state |
| `IStats` | iStats counters |
| `ApmState` | APM state |
| `AsmState` | ASM state |
| `BigipConfig` | BIG-IP configuration |
| `ProcDefinition` | procedure definition table |
| `NamespaceState` | namespace state |
| `InterpState` | interpreter state |
| `Process` | process creation / control |
| `ChannelIo` | channel I/O |
| `EventControl` | iRules event control flow |
| `Unknown` | unclassified effect |

### Source configuration references

Registry-owned source operand grammars for configuration objects. DataGroupComparison describes the comparison tail and its data-group operand; it grants no native execution authority.

| Value | Meaning |
|---|---|
| `DataGroupComparison` | data-group operand after a comparison item and operator |
| `DataGroupSearchComparison` | data-group operand before a comparison operator and item |
| `DataGroupLookup` | data-group operand after a literal or dynamic lookup key |

### Source deprecation advice

Typed source shape proposals owned by the selected Registry descriptor. Every edit needs original written word coordinates and review.

| Value | Meaning |
|---|---|
| `IruleMatchclass` | review proposal replacing the declared legacy shape with class match |

### Source index bounds

The source index relationship vocabulary, independently of native operation identity or runtime values.

| Value | Meaning |
|---|---|
| `ListIndex` | literal list index descent |
| `ListRange` | literal list slice bounds |
| `ListReplace` | literal list replacement bounds |
| `StringIndex` | literal string character index |
| `StringRange` | literal string slice bounds |
| `StringReplace` | literal string replacement bounds |
| `StringInsert` | literal string insertion bounds |

### Source path operations

The shared source algebra for joining paths, taking a parent directory, lexically normalising an anchored path or using an explicitly supplied document filename. Runtime execution and filesystem state remain separate.

| Value | Meaning |
|---|---|
| `Join` | join exact source argument values |
| `Dirname` | parent directory in the explicit path algebra |
| `Normalize` | lexical normalisation of an anchored source path |
| `ScriptPath` | explicit caller-supplied document filename |

### Storage types

The container kind a written variable ends up holding — list, dict, or array — so later reads are understood and kind mix-ups flagged.

| Value | Meaning |
|---|---|
| `Dict` | the target variable holds a dict |
| `List` | the target variable holds a list |
| `Array` | the target is a Tcl array |

### Taint colours

How untrusted data is tracked. A value read from the network is marked `TAINTED`; every value derived from it inherits the mark. Sanitisers and validators add colours — `HTML_ESCAPED`, `CRLF_FREE`, `IP_ADDRESS` — recording what has been *proved* about the value. A sink (output, exec, SQL, log) then checks arriving values: raw taint is a finding, while taint carrying the colour that sink accepts passes. Encoders also declare the colour that means "already encoded", which is how double-encoding is caught.

| Value | Meaning |
|---|---|
| `TAINTED` | attacker-controlled |
| `PATH_PREFIXED` | guaranteed to start with a path separator |
| `NON_DASH_PREFIXED` | cannot begin with `-` (option-injection safe) |
| `CRLF_FREE` | contains no CR or LF (header-injection safe) |
| `SHELL_ATOM` | a single shell atom (exec-safe) |
| `LIST_CANONICAL` | canonical list form (eval-safe) |
| `REGEX_LITERAL` | quoted as a regex literal |
| `PATH_NORMALISED` | path-normalised |
| `PATH_BOUNDED` | bounded within a known path root |
| `HEADER_TOKEN_SAFE` | safe as an HTTP header token |
| `HTML_ESCAPED` | HTML-escaped |
| `URL_ENCODED` | URL-encoded |
| `IP_ADDRESS` | a validated IP address |
| `PORT` | a validated port number |
| `FQDN` | a validated fully-qualified domain name |
| `PATH_JOINED` | produced by `file join` |
| `CHANNEL` | an I/O channel handle |

### Traits

The registry's behavioural vocabulary — one flag per fact a consumer might need: evaluates its argument as code, alters control flow, creates an upvar-style alias, is a taint sink, is hidden in safe interpreters, and so on. Analyses read traits instead of matching command names, which is why setting the right traits on your command buys the same treatment the built-ins get. Search this list before assuming a behaviour cannot be expressed.

| Value | Meaning |
|---|---|
| `CONTROL_FLOW` | alters control flow |
| `LANGUAGE_KEYWORD` | a language keyword rather than a plain command |
| `HAS_BOOLEAN_COND` | takes a boolean condition |
| `TERMINATES_BLOCK` | terminates the enclosing basic block |
| `TERMINATES_PROCESS` | terminates the interpreter process without Tcl unwinding |
| `HAS_LOOP_BODY` | takes a loop body |
| `NEVER_INLINE_BODY` | its body must never be inlined |
| `LOOP_LIST_HEADER` | a loop header with list-expression arguments |
| `CSE_CANDIDATE` | eligible for common-subexpression elimination |
| `PURE_EVALUATION` | evaluation itself has no side effects |
| `DEFINES_PROCEDURE` | defines a procedure |
| `DESTROYS_VARIABLE` | destroys a variable |
| `READS_BEFORE_WRITE` | reads its target before writing it |
| `CONDITIONAL_VARIABLE_WRITE` | writes its target variables only when a runtime match succeeds |
| `UNCONDITIONAL_VARIABLE_WRITE` | writes every target variable whenever it completes |
| `CREATES_SCOPE_ALIAS` | creates an upvar-like scope alias |
| `ALIASES_GLOBAL` | creates an alias to the interpreter global namespace |
| `CREATES_BARRIER` | creates an analysis barrier |
| `EVALUATES_CODE` | evaluates its argument as code |
| `PERFORMS_SUBSTITUTION` | performs Tcl substitution |
| `OPENS_CHANNEL` | opens an I/O channel |
| `SOURCES_FILE` | sources another file |
| `IS_EVENT_HANDLER` | an iRules event handler |
| `UNNORMALISED_HTTP_GETTER` | returns unnormalised HTTP data |
| `REQUIRES_HTTP_CONTEXT` | requires an uncommitted HTTP transaction |
| `RETURNS_PATH` | returns a filesystem path |
| `IS_UNESCAPE` | performs unescaping or decoding |
| `PRODUCES_CANONICAL_LIST` | produces a canonical list |
| `BUILDS_COMMAND_PREFIX` | builds a command prefix |
| `WRAPS_COMMAND_PREFIX` | wraps a script into a command prefix |
| `UNSAFE` | unsafe in sandboxed dialects |
| `IS_SIDE_SWITCH` | switches the iRules connection side |
| `IRULES_TOP_LEVEL_ONLY` | iRules: valid only at the top level |
| `SETS_EVENT_PRIORITY` | sets the inherited iRules event priority |
| `IS_OO_METACLASS` | a TclOO metaclass factory |
| `OBJECT_COMMAND_SURFACE` | a TclOO object-command method surface |
| `CONFIGURES_BY_PROPERTY` | answers `configure` from declared properties |
| `ABSTRACT_CLASS_FACTORY` | manufactures classes that cannot create instances |
| `DIAGRAM_ACTION` | an action node in extracted diagrams |
| `NEEDS_START_CMD` | needs an explicit start command |
| `TAINT_SINK` | a taint sink |
| `TAINT_SOURCE` | a taint source |
| `TAINT_SOURCE_ZERO_ARGS` | a zero-argument taint source |
| `TAINTS_VAR_WRITES` | taints variables written by the command |
| `CONFIGURES_INSTANCE_OPTIONS` | configures options declared by the receiver's class |
| `CREATES_DYNAMIC_BARRIER` | creates a dynamic (eval-like) barrier |
| `INVOKES_USER_PROC` | invokes a user-defined procedure |
| `BYTE_COMPILED` | byte-compiled by C Tcl |
| `NOT_PROC_FACTORY` | never defines a procedure |
| `FRAMELESS_RUNTIME` | runs without pushing a call frame |
| `FIRST_ARG_VARNAME` | its first argument is a variable name |
| `WHOLE_ARRAY_ARG` | takes a whole array as an argument |
| `DYNAMIC_EVAL_BODY` | its body is evaluated dynamically |
| `INTROSPECTS_BY_NAME` | introspects state by name |
| `CURRENT_FRAME_INTROSPECTION` | observes the current Tcl call frame |
| `EXPANSION_ESCAPE_SAFE` | expanded arguments cannot introduce a frame-sensitive name |
| `TARGETS_VARIABLE_BY_NAME` | targets a variable by name |
| `FRAME_HASH_BUILTIN` | a frame-hash builtin |
| `REFLECTS_COMMAND_NAMES` | can observe procedure names as data |
| `ALIASES_CALLER_FRAME` | aliases variables out of a runtime-chosen caller frame |
| `OVERRIDABLE_LIBRARY_PROC` | a library proc a script may override |
| `STRUCTURALLY_CHECKED_ARITY` | arity is checked structurally, not by range |
| `EXPR_CONCATENATES_ARGS` | concatenates its arguments into one expression |
| `SCRIPT_CONCATENATES_ARGS` | concatenates its trailing words into one script |
| `SCRIPT_APPENDS_LIST_ARGS` | appends its trailing words to the script as list elements |
| `ESTABLISHES_VARIABLE_TRACE` | establishes a variable trace |
| `TRANSFERS_CONTROL` | transfers control elsewhere |
| `COROUTINE_PRIMITIVE` | participates in Tcl coroutine execution |
| `FIRE_AND_FORGET_TEARDOWN` | fire-and-forget teardown |
| `OPERATOR_COMMAND` | an operator in command form |
| `TCLOO_NEXT_CHAIN` | participates in the TclOO next chain |
| `TCLOO_SELF_DISPATCH` | dispatches on the current TclOO object |
| `TCLOO_INTROSPECTION` | introspects the current TclOO method context |
| `BRANCH_SELECTED_BODY` | its bodies run at most once, chosen by a branch |
| `CATCHABLE_THROW` | throws a catchable error |
| `BREAKS_LOOP` | breaks out of a loop |
| `CONTINUES_LOOP` | continues a loop |
| `REPLACES_FRAME` | replaces the current call frame |
| `SAFE_INTERP_HIDDEN` | hidden in a safe interpreter |
| `PROVIDES_PACKAGE` | declares this file a loadable package |
| `LOADS_EXTERNAL_UNIT` | runs another unit's script in this interpreter |
| `EXPORTS_COMMAND` | publishes a command name for another unit |
| `UNRESOLVED_COMMAND_HANDLER` | handles the dialect's unresolved command words |
| `EVALUATES_IN_SHIFTED_FRAME` | runs its body script in another stack frame |
| `INSTALLS_NAMED_DEFINITION` | installs, moves, or extends a definition named by an argument |
| `TCLOO_METHOD_CONTEXT` | resolves only inside a TclOO method body |
| `TCLOO_BINDS_METHOD_ALIAS` | binds bareword aliases for methods of the current object |
| `TCLOO_REQUIRES_METHOD_FRAME` | calling it needs a real method invocation, not just an object frame |
| `DECLARES_NAMESPACE` | declares the namespace its NamespaceName word names |
| `TK_GEOMETRY_MANAGER` | a Tk geometry manager |
| `DEFERS_BODY` | stores its script argument instead of running it; unset means the body is treated as executed |
| `BODY_RUNS_IN_OWN_FRAME` | the script it stores is a definition body that runs in a frame of its own, not a callback |
| `DEFINITION_BODY_MEMBER_ONLY` | legal only inside a definition body that declares it as a member |
| `TCLOO_RUNTIME_HANDLE_RESULT` | returns a run-time TclOO object or class handle |
| `THREAD_PRIMITIVE` | participates in Tcl thread execution |

### Transform conditions

The argument-shape proofs a command can require before its taint transform colour is claimed. A command whose sanitising effect comes from the literal it was given — `string map` with a mapping that deletes CR and LF — earns its colour call by call, not once for the command.

| Value | Meaning |
|---|---|
| `MappingDeletesCrlf` | the call's braced mapping provably deletes every CR and LF (`string map`) |
| `RegsubQuotesRegexMetacharacters` | a string-returning `regsub -all` backslash-escapes every ARE metacharacter (`regsub`) |
| `MappingSanitises` | the call's braced mapping earns each declared colour it proves: CRLF_FREE when it deletes CR and LF, HTML_ESCAPED when it escapes & < > " ' (`string map`) |

### Value types

The internal representation a Tcl value carries alongside its string form — what a Tcl developer meets as shimmering. Used for return types and argument expectations. `Numeric` is "Int or Double"; `String` means a plain string with no cached structure.

| Value | Meaning |
|---|---|
| `String` | pure string, no cached intrep |
| `Int` | integer |
| `Double` | double-precision float |
| `Boolean` | boolean |
| `List` | Tcl list |
| `Dict` | Tcl dict |
| `ByteArray` | byte array (binary data) |
| `Numeric` | abstract join of Int and Double |
| `Object` | TclOO object instance |
| `Channel` | I/O channel handle |

### Variable scopes

Where a variable-name option resolves an unqualified name. Use `CurrentFrame` for normal Tcl call-frame lookup and `Global` only when the command's documentation defines an interpreter-global link.

| Value | Meaning |
|---|---|
| `CurrentFrame` | unqualified names resolve in the invocation's current Tcl frame |
| `Global` | unqualified names resolve from the interpreter's global namespace |

### iRules source flow grammars

Select the source operation grammar. Original operands and command bindings remain necessary; the declaration supplies no reached handler, body entry or successful effect.

| Value | Meaning |
|---|---|
| `DropsConnection` | Possible source connection drop requiring a following guard |
| `ReturnsDnsPacket` | Possible source DNS return requiring a following script return |
| `EventControl` | Effective source operands choose later event suppression |
