# SpecTcl — syntax specification

This reference describes the supported SpecTcl vocabulary and its limits.
See [spec-packs.md](../registry/spec-packs.md) for pack loading and evaluation.

## Examples

Each example identifies its corresponding native descriptor for equivalence
checks and demonstrates the listed features.

| Example | Native descriptor | Features demonstrated |
|---|---|---|
| [`lsort.tclspec`](lsort.tclspec) | `commands/tcl/lsort_.rs` | option rows, command-prefix options, integer domains, per-option dialect gates |
| [`foreach.tclspec`](foreach.tclspec) | `commands/tcl/foreach_.rs` | stepped arity, repeated-argument layouts, clause groups and evaluated-cardinality hooks |
| [`string.tclspec`](string.tclspec) | `commands/tcl/string_.rs` (`length`, `is`, `map`, `range`) | pack-level shared tables, closed value sets, subcommand facts, const-folds as Tcl |
| [`switch.tclspec`](switch.tclspec) | `commands/tcl/switch_.rs` | `-also` arity, an inline `case_list`, option-skipping in a resolver |
| [`if.tclspec`](if.tclspec) | `commands/tcl/if_.rs` | the declarative `clause_grammar` |
| [`oo-class.tclspec`](oo-class.tclspec) | `commands/tcl/oo_class.rs` | manufacturer rows, derived role resolvers, named descriptors |
| [`geturl.tclspec`](geturl.tclspec) | `commands/tcllib/uri__geturl.rs` + `commands/stdlib/http__geturl.rs` | package gating, tri-state index lists, credential options |
| [`irules-http-header.tclspec`](irules-http-header.tclspec) | `commands/irules/http__header.rs` | event requirements, subcommand-scoped taint sinks |
| [`upvar.tclspec`](upvar.tclspec) | `commands/tcl/upvar_.rs` | `frame_effect`, and state transitions derived from it |
| [`snit-type.tclspec`](snit-type.tclspec) | `commands/tcllib/snit__type.rs` + `definer.rs`'s `SNIT_GRAMMAR` | the inline `definition_body` grammar: member rows, built-in method rows, member-body commands, bare-word construction |
| [`return.tclspec`](return.tclspec) | `commands/tcl/return_.rs` | the option-arity hook inside an option row, a context gate, per-option dialect gates, dialect-gated form rows |

## Shape of a pack

```tcl
speclib <pack-name> <dsl-version> {
    default      <key> <value>…   ;# pack-wide default for one availability key
    display_name {…}              ;# the pack's human-readable name
    file_extension <ext> ?-name {…}? ?-dialect DIALECT?  ;# one extension row
    ambient_package <name> <version>  ;# a package the dialect provides
    special_var  <name> -kind K -access A -origin O ?-dialects {…}? ?-startup B?  ;# a global it provides
    values       <name> { … }     ;# a shared argument-value table
    hook         <name> {params} { … }  ;# a shared hook body
    descriptor   <key> <name> { … }     ;# a shared block-valued descriptor
    command      <name> ?-override? { … }
}
```

A pack is **one Tcl program, evaluated in a sandbox**: the
declarations below are the registration commands it calls, and a
straight-line pack — which is what nearly every pack is — registers
exactly the statements it is written as. Every declaration is
`word word…` with braced words for blocks and prose, and the blocks that
have a body (`command`, `subcommand`, `environment`, `dialect`) run that
body as a script, so a variable, a `foreach`, or an `if` works inside
them. What each row *means* is still decided by that row's own reader,
never by the program. Hook bodies are the one Tcl evaluated later, at
query time, in the sandbox described below.

`speclib`'s version is the **DSL vocabulary version**, not the library's:
it gates hard breaks (a word whose *meaning* changed), never additions.
It is the **only** loader directive; a `pragma` statement is an unknown
property, dropped with a logged notice.

The current vocabulary is **2.3**. `1`, `1.0`, `1.1`, `1.2`, `2.0`, `2.1`, `2.2`
and `2.3` all name a vocabulary the loader reads in full. A pack declaring a newer
*minor* of a major the loader knows still loads, with a notice saying
which vocabulary the loader knows — it only loses the words that server
has never heard of. A newer **major** is the one case that fails closed;
the two rules below say why.

### Vocabulary compatibility

The loader accepts all documented forms for supported vocabulary versions.
Lifecycle flags `-introduced`, `-deprecated` and `-retired` select the entity's
own package axis. A `value` row's `-min-tcl` independently selects the Tcl core
axis.

An `arity` row without lifecycle flags supplies the plain arity. With flags it
supplies a signature window; windows must not overlap. Consecutive windows
therefore use `-retired` at the next window's `-introduced` bound. An `arg` row's
flags gate its whole row. `ambient_package` states the version of a package
provided by the dialect without a `package require`.

Value transfers at command, subcommand and `refine` scope use `semantics`,
`evaluate` and `facts`, with the innermost declaration winning. `none` withdraws
the corresponding declaration. `evaluate` supports direct, expression, native
and declared-implementation routes with an explicit host, inputs, dependencies
and budget. `semantics` declares effects, results, stores and iteration; `facts`
declares result facts. An option can decline evaluation with `-evaluate none`
and an explicit `-evaluate-reason`.

`dialects` and `available` project onto the same internal representation.
Equivalent declarations load to byte-equal specs, and `tcl spec upgrade`
rewrites supported 1.x source forms mechanically.

`dialects` and `available` project onto the same internal availability
representation; `tcl spec upgrade` rewrites supported 1.x source vocabulary.

`codegen_hook`, `inline_codegen_hook` and `semantic_operation` accept lifecycle
windows at command and subcommand scope. A window selects the primary Tcl core
release; an unsettled release selects no stamp, and a subcommand's decline
does not borrow its parent's stamp. Windows cannot overlap; an invalid window
is not widened to all releases. Forms take no window. Registry
`native_lowering` windows have no pack spelling.

The loader applies these validation rules:

- An unsupported **major** fails the whole pack closed. Nothing loads, and
  one notice says why. A major defines word meanings, so reading only the
  recognised words of an unsupported major cannot establish a valid contract. An unknown *minor* within a
  supported major keeps loading maximally, because a minor is only ever
  additive.
- An unknown word in a pack declaring a vocabulary the loader postdates is
  classified by what dropping it would do. Prose warns and drops, as ever.
  A shape or value word leaves the command known but **degraded**, so the
  affected capability answers `Unknown` rather than confidently. A
  security, control-flow, binding, lowering, or codegen word — and every
  unknown word inside a `dialect` or `environment` block — excludes the
  command or the block outright. No taint verdict is better than one
  reached by ignoring the field that would have changed it.

An unknown word in a pack whose vocabulary the loader knows in full is an
author's typo, not a meaning being dropped, and keeps the plain
warn-and-drop treatment.

**Statement separation is ordinary Tcl.** Statements end at a newline or
at a `;`, so a short declaration can be written on one line —
`subcommand at { arity 1 ; detail {Get header name by index.} ;
synopsis {HTTP::header at <index>} }`, as
[`irules-http-header.tclspec`](irules-http-header.tclspec) does
throughout. The trap that comes with it is also ordinary Tcl: a `#` only
starts a comment **where a command word would start**, so
`arity 2 # not a comment` passes `#` and `not` and `a` and `comment` to
the `arity` row as flags (all four dropped with a notice), and a trailing
comment on a statement needs the `;#` spelling. Both behaviours are the
Tcl an author already knows; they are written down here because a spec
pack looks like data and invites the assumption that it is not a script.

## Words and values

| shape | spelling | notes |
|---|---|---|
| bool | `mutator`, `mutator yes`, `mutator no` | the bare word means `yes`; **absent** means the field's default |
| tri-state bool | `xc_translatable no` | the argument is required — absent is `unset`, which is not `false` |
| count / index | `reserved_trailing_words 2` | plain integer |
| text | `taint_output_sink IRULE3002` | brace it when it has spaces |
| prose | `description { … }` | a braced word may span lines; **every byte between the braces is the value**, newlines included — see "Brace-quoted prose" below |
| text list | `excluded_events {HTTP_REQUEST CLIENT_ACCEPTED}` | a Tcl list |
| index list | `taint_network_sink_args {0}` | tri-state where the field is: `{}` is *declared empty*, absent is *unset* |
| enum | `body_kind Structural` | the variant name **verbatim** from the studio catalogue |
| enum + payload | `var_write_typing {ElementsOf 0}` | variant word first, then its fields in declaration order |
| flag set | `traits {CSE_CANDIDATE BUILDS_COMMAND_PREFIX}` | member words verbatim; unioned. `PURE` is retired: purity is derived from complete facts domains, and a `traits {PURE}` spelling is dropped with a notice |
| dialect set | `dialects {all-tcl f5-irules}` | the 1.x word; members verbatim, plus the set words below |
| availability | `available {tcl 8.6-} {package Tk 8.5-8.6}` | the 2.0 spelling of the same claim, one provider per braced word: `tcl RANGE`, `jim RANGE`, `f5-irules`, `package NAME ?RANGE?`; `RANGE` in Tcl requirement syntax, a bare release naming that line only |

`variable_receivers {0 2}` declares combined argv variable-name positions
relative to the selected command or subcommand. A refinement may replace that
list. Omission or `variable_receivers inherit` inherits the applicable parent;
`variable_receivers {}` explicitly withdraws the grammar. Positions must be
unique integers from 0 to 255. The metadata requires a matching selected
`VarRead` or `VarWrite` role and accepted arity before a consumer uses it. It
selects naming geometry only: an element-shaped receiver may still produce a
guest error, and this row supplies no native handler, compiler local, cell
lifetime or normal-completion proof. Alias and lexical substitution purposes
have separate descriptors.

**Dialect set words.** Members are exactly as `fields.md` spells them
(`tcl8.4` … `tcl9.1`, `f5-irules`, `f5-iapps`, `tk`, `expect`, `bpf`,
`f5-tmsh`, `f5-bigip`). Two shorthands are added because writing five
version bits per option is unreadable: a `+` suffix on any Tcl version
means "and later" (`tcl8.5+`), and `all-tcl` / `tcl8.x` name the two
common closures. `{all-tcl f5-irules}` is `ALL_TCL.union(IRULES)`.

**Arity** is one range word plus modifiers, mirroring the five `Arity`
fields:

| written | means |
|---|---|
| `arity 3` | exactly 3 |
| `arity 1..2` | 1 to 2 |
| `arity 1..` | at least 1 |
| `arity ..2` | 0 to 2 |
| `arity ..` | any |
| `arity 3.. -step 2` | 3, 5, 7, … (`foreach`) |
| `arity 3.. -step 2 -also 2` | that, plus exactly 2 (`switch`'s braced form) |
| `arity 0..1 -positionals` | zero or one positional operand after the declared option prefix (`interp create`) |

Without `-positionals`, the signature counts every argument after the command
and selected subcommand, including option words and their values. `-positionals`
uses the owning option grammar; an unknown or invalid option layout leaves the
count unknown. The modifier is available from SpecTcl 2.1 and also applies to
subcommands, refinements, and
release-specific arity rows.

`max` and `min` are accepted as integer-domain sentinels
(`-integer {Range 2 max}`).

## Statements

`source_configuration_reference DataGroupComparison` is a subcommand property
for readonly configuration-reference advice. It selects the shared three-word
item/operator/reference layout after known options. A computed ordinary item
can leave selection unknown; the reference still needs an original literal
and source extent. This metadata supplies no handler acceptance or live
configuration-object identity. Omission or an invalid layout declines advice.

### Per-argument facts

Seven schema keys are indexed by the same argument position, and reading
them as seven parallel tables is the single worst thing about the `.rs`
form. The DSL collapses them into one row per index — not every flag is
used together, but every one belongs to the same word:

```tcl
arg 0 -type String -shimmers -transparent {ByteArray} \
      -values-from is-classes -closed
arg 1 -role Body -layout InlineScript
arg 2 -appends {Exactly 2}
arg 3 -domain {Range 0 max}
```

| flag | fills |
|---|---|
| `-role ROLE` | `arg_roles` |
| `-type T`, `-shimmers`, `-transparent {T …}` | `arg_types` |
| `-values {…}` / `-values-from NAME` | `arg_values` |
| `-closed` | `closed_value_args` |
| `-layout BlockScript\|InlineScript` | `arg_presentation` |
| `-appends {Exactly N}` | `command_prefixes` (implies `-role CommandPrefix`) |
| `-domain {Range LO HI}\|Port\|Any` | `arg_domains` (since 2.3) |

Indices are 0-based after the command name, or after the subcommand word
inside a `subcommand` block — the same coordinates the registry uses. An
index above 255 is dropped with a notice, matching the `u8` tables.

### Option rows

```tcl
option -stride -takes strideLength -integer {Range 2 max} -dialects tcl8.6+ \
       -detail {Treat list as consecutive groups of strideLength elements …}
option -textvariable -takes varName -role VarWrite -also-role VarRead \
       -taints-var-write -variable-scope Global
option -command -takes script -role Body -body-kind Structural \
       -script-timing Deferred
option -validatecommand -takes script -role Body -body-kind Structural \
       -script-timing Deferred -callback-taint-inputs {%P %s %S}
```

`-takes HINT` is what makes an option a value option; without it the
option is a flag. The value's own fields are flags on the same row:
`-arity {Fixed 4}`, `-arity-hook`, `-role`, `-also-role`, `-body-kind`,
`-script-timing SameInvocation|Deferred|ReferenceOnly`,
`-callback-taint-inputs {%P …}`,
`-variable-scope CurrentFrame|Global`,
`-values` / `-values-from`, `-closed`, `-accept-prefix` (since 2.3: a unique
prefix of a value is accepted as that value), `-integer`, `-appends`,
`-taints-var-write`. The last flag marks only a variable-valued option whose
linked variable can receive external input; it does not taint display-only
links. `-script-timing` applies to `Body`, `LambdaLiteral`, and
`CommandPrefix` values and is independent of `-body-kind`: the former says
whether the body can affect this invocation's control flow; the latter says
which frame it uses. `SameInvocation` is the default. Use `Deferred` for a
stored callback and `ReferenceOnly` when code is identified but not invoked,
never merely because the command also has deferred forms. The
`CurrentFrame` variable-scope default follows normal Tcl lookup. Use `Global`
only when the command's documentation says an unqualified variable-name option
links interpreter-global state; Tk `-textvariable` and `-variable` are the
canonical examples, so `value` written inside a proc denotes `::value`.
`-callback-taint-inputs` is valid only on a deferred executable value and
lists the external substitutions that become taint sources at invocation. The
finite Tk vocabulary is `%P`, `%s`, `%S` (editable validation text) and `%A`,
`%K` (typed key-event text); `%W`, `%d`, `%i`, and `%V` are framework metadata
and are rejected. A positional deferred callback uses the parallel command or
subcommand property `callback_taint_inputs {{INDEX {%A %K}} …}`. Literal
scripts and `[list command …]` prefixes are analysed; dynamic builders abstain.
Each replay has an independent synthetic callback frame and a direct external
source seed, so one handler's locals or abnormal completion cannot change a
sibling diagnostic. Calls to real global procedures retain normal
interprocedural propagation. Explicit shared globals remain a deliberate
limit: independently fired events can race, and the analyser does not infer an
event ordering for `::state`-style communication.
The option's own fields are `-detail`, `-aliases`, `-dialects`,
`-min-abbrev`, and the four lifecycle flags `-introduced` /
`-deprecated` / `-retired` / `-deprecation-fix`.

`-deprecation-fix {…}` takes **one block word** carrying the same flags the
command-level `deprecation_fix` statement takes — `{-replace WORD
?-replace-arg N|-replace-invocation? -description {…} -safety S}` — because a
hook is more than one word and every other flag value is exactly one. Only
the data form has a spelling; the contextual-callback variant names registry
code and stays reference-only.

`-arity` takes the static shapes (`{Fixed N}`; `One` is the default) and
the two data forms of an optional value: `{OptionalOneOf V …}` takes the
next word only when it is one of the literals (UPF `-transitive
?TRUE|FALSE?`), and `OptionalNotOption` takes it only when it is there and
does not begin with `-` (UPF `-feedthrough ?name?`). Prefer them to a hook
body that says the same: they are answered without a VM. `OptionArity`'s
remaining variant is a hook, and it gets its own
flag, `-arity-hook {words ctx} { … }` (or `-arity-hook -native ID`),
because a hook is *two* words — a parameter list and a body — where every
other flag value is one, and because a row parser must not have to tell
`{words ctx}` from an enum payload by inspection. See "The option-arity
hook" under Hooks, and [`return.tclspec`](return.tclspec).

### Options with semantic effects

An option that turns a declared axis on or off, suppresses a role, changes
the trailing-operand reservation, or ends option parsing states it with
`-effect` and `-family`
(`docs/design/compiler/registry-consumer-contracts.md` § *Options with
semantic effects*); a family the command's own options cite is declared
once with `option_effect_family`, at command or subcommand scope:

```tcl
option_effect_family negated { base all-on  combine accumulate }
option_effect_family positive { base all-off combine accumulate \
                                -introduced 9.1 }
option -nobackslashes -effect {disables substitution backslashes} \
                      -family negated
option -backslashes   -effect {selects substitution backslashes} \
                      -family positive -introduced 9.1
```

`-effect`'s value is `{disables AXIS VALUE}`, `{selects AXIS VALUE}`,
`{suppresses-role ROLE}`, `{reserves-trailing-words N}`, or the bare
`ends-options`; `ROLE` is an `ArgRole` spelling (`-role`'s own vocabulary).
The closed axis vocabulary: `substitution backslashes|commands|variables`,
`pattern-language` (the `PatternType` spellings `Glob`/`Regex`, `pattern
-language`'s own — every other axis has its own lowercase word instead),
`case-sensitivity` (no value: it is a plain on/off axis), and `selection
exact|glob|regexp|other`. `option_effect_family`'s `base` is `all-on`,
`all-off`, or `{only AXIS VALUE}`; `combine` is `accumulate` (every
matching option's effect applies) or `last-wins` (each option resets the
family before applying); `-introduced V` gates the family from `V` onward
on the command's own core-Tcl axis, the same reading `-introduced` carries
everywhere else in this vocabulary. `subst.tclspec` is this row's own
worked example, ported from the design page's `command subst { … }` body
verbatim.

### Other rows

```tcl
form Default {lsort ?options? list}
side_effect HttpHeader -reads -writes -side Both
repeat LoopVarList -from 0 -stride 2 -exclude-trailing 1
manufacturer create -names-instance-at 1 -definition-body-at 2 -constructor-args-from 2
option_conflict {-glob -regexp}
setter_constraint 0 -prefix / -code IRULE3101 -message {…}
sub_subcommand isa -detail {…} -synopsis {…}
oo_context_fact class DefiningClass
versioned_arg_value 0 utf-8 -introduced 8.6
```

**Every one of these rows a version can gate takes the three lifecycle
flags** (vocabulary 1.1), written last on the row and in this order:

```tcl
form Default {chan close chan ?direction?} -introduced 8.6
side_effect FileIo -writes -introduced 1.4 -deprecated 2.0 -retired 3.0
option_conflict {-glob -regexp} -introduced 8.5
sub_subcommand call -detail {…} -introduced 9.0
```

### How completely the effects are known (`effects`)

A scope's `side_effect` rows say what it does; the `effects` row says how
much of that is known (issue #1712). Without it, rows are a lower bound and
no rows claim nothing, so an empty list is never read as "no effects".

```tcl
effects -partial                     ;# the rows hold; there may be more (also: none known yet)
effects -complete {8.4 9.1}          ;# the rows are every effect, 8.4 through 9.1 inclusive
effects -complete {9.0 9.0}          ;# evidenced for 9.0 only; elsewhere still a lower bound
effects -complete {package struct::list}           ;# a package's own implementation, every version
effects -complete {package mypkg 1.2 2.0}          ;# half-open on the package's version axis
```

`-complete` is a claim about the implementation, evidenced from its source
for the releases named; one release never vouches for another, and a query
that does not name a release is complete only when every release on the
ladder is. Only a complete, empty list lets purity be derived. The row
works in a command, `subcommand` and `refine` body; in a `refine` body,
`side_effects none` is still the spelling for "replaces the parent's effects
with none known".

The single-valued domains carry the same claim as flags after their value,
so the value stays the row's first word:

```tcl
world_effects none -complete {8.4 9.1}   ;# no world access, evidenced 8.4 through 9.1
world_effects none                       ;# stated, but only a lower bound
completion {Ok Error} -complete {8.4 9.1} ;# finishes only normally or with an error
result_stability ReferentiallyTransparent -complete {8.4 9.1}
state_transitions {} -complete {8.4 9.1}  ;# no command, namespace, trace or alias comes into being
```

Taint is spread over many rows (sources, sinks, transforms, callback
inputs), so its completeness is a row of its own, read like `effects`:

```tcl
taint -complete {8.4 9.1}   ;# the taint rows here are all of it; none means none
taint -partial              ;# what is stated holds, and there may be more
```

Any stated taint row already reads back as `Partial`; no taint row and no
`taint` row claim nothing.

No row is `Unknown`; a row without flags is `Partial`; each `-complete`
window closes it for those releases. `-partial` is accepted for symmetry.

A second-level operation whose options are not its siblings' takes a block
instead of staying a flag row — the only reason to write one:

```tcl
sub_subcommand configure -detail {…} -synopsis {…} {
    option -namespace -detail {…}
    option -map -takes dict -detail {…}
}
```

**No block and an empty block are different claims.** No block means the
operation says nothing about options, so the owning subcommand's table
applies. An empty block means this operation takes *no* options, and the
subcommand's table must not leak into it:

```tcl
sub_subcommand exists -detail {…} -synopsis {…} {}
```

`versioned_arg_value N VALUE ?-introduced V? ?-deprecated V? ?-retired V?`
is legal in a `command` body as well as in a `subcommand` one, and means the
same thing at both: one literal value of one argument index, gated on the
owning package's axis.

### Documentation

```tcl
hover {
    summary  {Sort the elements of a list.}
    synopsis {lsort ?options? list}      ;# repeatable, in order
    description { … }                    ;# HoverSnippet.snippet
    source   {Tcl lsort(n)}
    example  { … }                       ;# repeatable, joined with newlines
    returns  { … }                       ;# HoverSnippet.return_value
}
```

Three words are renamed from their Rust field names — `snippet` →
`description`, `examples` → `example` (repeatable), `return_value` →
`returns`. These are the fields authors write most, and `snippet` in
particular describes prose that is not a snippet. The rename is recorded
in the coverage matrix; nothing else in the DSL renames a key.

This is where the DSL beats the `.rs` outright: a braced word keeps real
newlines and literal backslashes, so a multi-line example is written as
itself instead of as one `"…\n…\\w…"` string.

An `example` whose braced word starts with a `code` row is a **structured
example**, loaded into `CommandSpec::documentation_examples` rather than
the hover text:

```tcl
hover {
    example {
        code {set n [llength $items]}
        carrier 0 llength                  ;# optional: the command it is about
        note 0 {$items} {supplies the list} ;# repeatable, in execution order
        note 0 llength {returns the count}
    }
}
```

Lines count from 0 and every `carrier` / `note` text must occur on its
line, or the loader refuses the example with a notice. The Studio's
`validate` report runs the same source-alignment and causal-order checks
on it that guard the built-in examples (`example_errors`). A plain
`example {…}` without a `code` row keeps its meaning as hover text; only a
command's own `hover` takes structured examples.

### Pack-level declarations

```tcl
values is-classes {
    value alnum -detail {Any Unicode alphabet or digit character.}
    value dict  -min-tcl tcl9.0 -detail {Any proper dict structure …}
    value ok    -code 0 -detail {…}
    value gzip  -introduced 1.4 -retired 3.0 -detail {…}
}
descriptor world_effects class-factory-effects { … }
hook ascii-only-length {words ctx} { … }
default required_package mylib
```

A name declared in the pack shadows a shipped catalogue name of the same
kind, and the loader says so. `default` takes only availability/identity
keys (`dialects`, `required_package`, `tcllib_package`, the three
versions, `warn_missing_import`, `is_namespace_exported`); a command
stating the key itself wins.

**`display_name {…}`** is the pack's human-readable name (`display_name
{IEEE 1801 UPF}`), for editor surfaces that show a library rather than a
file. One per pack; a redeclaration keeps the last and draws a notice.

**`file_extension EXT ?-name {…}? ?-dialect DIALECT?`** declares one file
extension the pack's language is written under — the singular-row rule, one
row per extension. The extension is normalised to lower case without its
leading dot. `-name` is the extension's human-readable name for editor
pickers (`Unified Power Format`); `-dialect` must name a canonical dialect
profile, and routes files of that extension to the profile in dialect
detection's extension tier — a loaded pack is the source of truth for its
own extensions, consulted ahead of the `DialectProfile` catalogue's own
per-profile extension declarations, which remain as the no-packs
fallback. Bundled packs' rows also feed `cargo xtask
gen-editor-extensions`, which generates the editors' registered
extension/language lists from the catalogue plus the packs — so a bundled
pack's extension ships in every editor without hand-editing a manifest.
A `-dialect` that names no profile keeps
the row and drops only the routing, with a notice. Both statements are
additive vocabulary: a loader that predates them drops them with the
ordinary unknown-property notice, exactly per the compatibility policy, so
declaring them needs no vocabulary bump.

**`ambient_package NAME VERSION`** (1.2) declares that the pack's dialect
provides `NAME` at `VERSION` without a `package require` — the
pack-authored twin of an ambient `LibraryPin`. Both words are required;
a row with no version is dropped with a notice, because an ambient
package with no version would floor at nothing, which is what the row
exists to stop, and so is a row whose version is not a package version
(`ambient_package Tk junk`), because a floor the comparison cannot read
orders against the profile's pin as it happens to.

The version composes with the document's own `package require` lines and
the profile's library pin by taking the **greatest** — all three are
lower bounds. When two are equal the diagnostic names the one closest to
the author: the require in this file, then the pack in this workspace,
then the profile compiled into the server. Repeat the row across a
pack's files and the highest version wins, so merge order cannot lower a
floor.

The row is **unscoped**: it floors its package for every document the
pack is active in. To say a package is ambient under one of a pack's
environments and not another, write the placement inside that
environment — `environment NAME { ambient PACKAGE VERSION }` (2.0) —
and share a version between environments with an ordinary Tcl variable.
`ambient_package NAME VERSION -dialects {…}` is not vocabulary; the row
is dropped whole rather than applied everywhere, because dropping only
the flag would leave the wider claim standing. See
[`spec-packs.md`](../registry/spec-packs.md), "Scoping an ambient package".

**`special_var NAME -kind K -access A -origin O ?-dialects {…}? ?-startup
B?`** declares an interpreter-provided global the pack's dialect has — a
row of the special-variable registry, installed into the pack's registry
generation beside the shipped `SPECIAL_VARS` table and read through
`CommandRegistry::special_vars()`. `-kind` (`Scalar`, `Array`,
`Namespace`), `-access` (`ReadOnly`, `ReadWrite`) and `-origin`
(`Interpreter`, `AutoLoader`, `Platform`, `Environment`, `Dialect`) are
required, and a row missing one is dropped with a notice. `-dialects`
narrows where the variable exists, as a command's `dialects` row does
(unlike `ambient_package`, whose scoping is an environment placement);
a row naming none takes the pack's `default dialects`, else every Tcl
release, and one naming nothing this build knows is dropped rather than
widened. `-startup` (`None` by default; `Interpreter`, `TclInit`,
`TclMain`, `AppInit`, `ReadTrace`) is the lifecycle event that makes the
variable readable before user code. The statement is additive vocabulary
and needs no vocabulary bump; see
[`special-variable-registry.md`](../registry/special-variable-registry.md)
§ *Declaring one in a pack*.

### Block statements

Ten properties take a braced block instead of a value, and each may
instead name a `descriptor` or a shipped constant. Their inner words are
the descriptor's own field names, so nothing new has to be learnt:

| block | inner words |
|---|---|
| `hover` | `summary`, `synopsis`*, `description`, `source`, `example`*, `returns` |
| `values NAME` | `value V ?-detail {…}? ?-min-tcl VER? ?-code N? ?-introduced V? ?-deprecated V? ?-retired V?`* |
| `case_list` | `subject_args`, `two_arg_optionless_surface`, `fallthrough_body`, `value_options_require_regex`, `special_match_options`, `clause_flags`, `clause_regex_flag`, `clause_value_flags`, `clause_end_options_flag`, `clause_force_inline_flag`, `clause_force_list_flag`, `clause_force_list_shape` (`first_arg_only_remainder`), `allow_omitted_final_body`, `keyword_patterns {…} ?-final-only?`, `warn_unbraced_bodies`, `optional_subject_separator`, `default_mode exact\|glob\|regexp`, `pattern_words single\|lists` |
| `clause_grammar` | `head {slots} ?-timing T?`, `repeated KEYWORD {slots} ?-timing T? ?-pattern completion-code\|error-code-prefix? ?-conditional? ?-optional-keyword? ?-available V?`*, `once ?KEYWORD? {slots} ?-timing T?`*, `group N ?-timing T?`*, `tail ?KEYWORD? {slots} ?-timing T?`, `fallthrough_body WORD`, `default_clause ROW\|tail ?-final-only?`, `selection first-match\|all`; timings `selected\|always\|per-iteration\|init\|next\|protected`; a slot is `ROLE`, `?noise?` or `{ROLE optional}` |
| `event_requires` | `client_side`, `server_side`, `transport`, `profiles`, `also_in`, `init_only`, `flow`, `capability` |
| `world_effects` | `composition`, `access …`*, `callback -kinds {…} -reentrancy R`, `resolver`, `dynamic_fallback` |
| `state_transitions` | `composition Extend\|Replace`, `argument_shape Independent\|Positional`, `resolver none\|from-frame-effect\|-native ID\|{words ctx} {…}`, `widen -operands EveryArgument\|{Indices N …}\|{Strided FIRST STRIDE} -domains {…}`*, `covers SOURCE -domains {…}`*, `commit OnOkOnly\|MayCommitBeforeAbruptCompletion` |
| `object_class NAME` | `superclasses`, `allow_unknown_methods`, `method_prefix_matching`, `method NAME { … }`* (a `subcommand` body) |
| `definition_body` | `family`, `member KEYWORD … -effect E ?-shift S? ?-words W?`*, `member_option KEYWORD POS VALUE -role R ?-visibility V?`*, `implicit_vars`, `implicit_receiver_vars`, `member_body_namespace_path`, `builtin_type_methods`, `builtin_object_method …`*, `builtin_terminating_methods`, `member_body_command …`*, `bare_word_construction`, `dynamic_method_dispatch`, `manufacturer …`*, `unknown_dispatch_method`, `property_accessor_methods`; effects `{callable -receiver R -role K ?-name N? ?-params N? ?-body N?}`, `{forward ?-name N? ?-prefix N?}`, `{state-declaration per-instance\|per-type\|option}`, `{relation superclass\|mixin\|filter}`, `visibility`, `retraction`, `{init-script ?-body N? -timing at-definition\|at-construction}`, `configuration` |
| `body_scope` | `name`, `include_sibling_definitions`, `allow_unknown_commands`, `command NAME { … }`* |

`*` marks a repeatable row. `world_effects none` is the one-word
`WorldEffectDescriptor::EMPTY`. The last two are specified under
"Definer grammars and scoped bodies" below.

`implicit_receiver_vars` marks only the receiver-bearing subset of
`implicit_vars`; the shared reader checks both lists. It supplies vocabulary
inside the selected instance-callable body, independently of Native receiver
identity, actual variable contents and entered-frame proof.

Native result dependencies (`native_result`) are currently native descriptors,
with an explicit Spec Studio `GAPS` entry. Their selected-cell observer callbacks,
return result grammar and retained list representation require actual runtime
implementation proofs; the loadable authoring surface does not provide those.
The Studio schema and coverage inventory retain this loss explicitly.
This also covers `NamespaceCommandPrefix`: its scoped input dependency requires
the selected native wrapper, actual receiving namespace frame and dispatcher
incarnation. The DSL and Studio cannot author that runtime attestation; a
`WRAPS_COMMAND_PREFIX` trait alone cannot supply the native result recipe.

Expression coercion is authored with
`representation_effect {CoerceExpressionValues 0}`. It records source-object
parsing and coercion of reached lazy expression operands. Shared value aliases
must lose the same internal-representation evidence together; string contents
and variable-cell contents are unaffected by this descriptor.

### `refine` — one invocation form

`header_write NAME_INDEX VALUE_INDEX ?empty-result?` in a refinement
records the HTTP header name and value operands after the selected command
or subcommand. The indices are zero-based. Use `empty-result` when the form
is known to return an empty result.

An eleventh block, `refine NAME { … }`, is different in kind: it does not
have inner words of its own. A form is a **refinement** of the command or
subcommand that owns it, so it states the owning scope's own words about
one call shape, and the owning scope's own readers read them:

```tcl
subcommand cget {
    arity 0..1
    synopsis {pathName cget ?-option?}

    refine query {
        arity 0
        mutator no
        side_effect InterpState -reads
    }
    refine set {
        arity 1
        mutator yes
        side_effect InterpState -reads -writes
    }
}
```

The legal words are `arity`, `selector {WORD …} ?-exact?`,
`arg N -role ROLE`, `option …`, the four `option_*` relations,
`available` / `dialects`, `traits`, `mutator`, `side_effect …`,
`side_effects none`, `semantic_operation`, `result_stability`,
`representation_effect`, `world_effects`, `state_transitions`, and the
`-native` `lowering_hook` / `codegen_hook`. Anything else is an unknown
property: a fact that belongs on the parent cannot be lost inside a form.

Three rules matter:

- **Omission inherits.** No `traits` row means the parent's traits; an
  empty `traits {}` row replaces them with none. That difference is the
  point — it is how a zero-argument read form drops a mutation trait its
  conservative parent has to carry. `side_effects none` is the same
  distinction for effects.
- **`selector` is literal.** The words are matched statically from the
  start of the form's own argument list; a substituted or expanded word
  never matches, and abstains to the parent's facts while a longer
  selector is still possible. Unique-prefix matching is the default,
  because Tcl resolves unambiguous abbreviations; `-exact` opts out.
- **`arg` refines roles only.** The other `arg` columns (types, values,
  presentation) are properties of the command, shared by every form.

The descriptor's native halves — `completion`, `dispatch_dependencies`,
and `literal_argument_validator` — stay Rust-only. A shipped form that
carries one is reported when the Studio seeds a draft from it, so the
round trip never claims to preserve more than it does.

## Hooks

Eight fields across `CommandSpec` / `SubCommand`, plus one inside an
option row, are native function pointers. The DSL represents supported hooks
as **small pure Tcl bodies with proc-shaped signatures**:

```tcl
<field> {words ctx} { … body … }
```

or a reference to a shipped implementation:

```tcl
<field> -native <id>
```

`-native ID` is the spelling for **every field whose value names engine
code**: the function-pointer fields above and the closed compiler-hook
catalogues (`lowering_hook`, `codegen_hook`, `inline_codegen_hook`,
`analyser_hook`, `return_type_hook`, `bpf_op`). They share a spelling
because they share a
meaning — "the engine, by name" — and a load policy. IDs are
`command::hook` for a per-command implementation (`string::is`,
`oo::class::create`) and the bare catalogue variant for a shared one
(`Foreach`, `Upvar`). `semantic_operation` deliberately keeps the enum
spelling: it names an operation *identity*, not an implementation.

or, where the DSL can derive the behaviour from data the spec already
declares, a closed keyword — `arg_role_resolver from-manufacturers`,
`state_transitions … resolver from-frame-effect`, and the whole of
`clause_grammar`.

The tenth of those fields — the option-arity hook — is a *flag* on an
option row rather than a property statement, so it is written
`-arity-hook {words ctx} { … }` (or `-arity-hook -native ID`).
Everything in the rest of this section applies to it unchanged. So does
the resolver row of a `state_transitions` block, written `resolver
{words ctx} { … }` inside the block: its body states variable-cell alias
facts and nothing else (the verb table below).

### Inputs

`words` is a Tcl list of the call's argument words **after the command
name** — or after the subcommand word, for a hook on a `subcommand`.
That is exactly the `args: &[&str]` every current hook receives.

`ctx` is a dict. Keys always present:

| key | value |
|---|---|
| `command` | the resolved command name |
| `subcommand` | the resolved subcommand word, or empty |
| `nwords` | `[llength $words]`, for symmetry with the argv-shaped hooks |
| `kinds` | one word per element of `words`: `literal`, `known-bytes`, `dynamic`, `expanded`, or `opaque`; `known-bytes` retains one native-value argv position while the logical `words` entry remains unavailable |
| `tcl-version` | `8.4` … `9.1`, or empty when the profile has no evaluation point: a Tcl release gives its own, a vendor fork whose release was measured (iRules, iApps, tmsh) gives that release, and a profile nothing measured gives none |
| `dialect` | the active dialect member word |
| `in-event-body` | `0` / `1` — the one lexical fact `context_gate` takes today |

`kinds` is the load-bearing part for `literal_argument_validator`, whose
Rust signature takes `InvocationArguments` rather than plain strings
precisely so a substituted or `{*}`-expanded word cannot be mistaken for a
value. A word whose kind is not `literal` appears in `words` as the empty
string, so a hook that forgets to check `kinds` sees nothing rather than
source spelling.

**One family adds keys of its own**, because it is the only one whose
Rust signature takes more than `args`
(`fn(args: &[&str], start: usize)`):

| family | extra `ctx` keys |
|---|---|
| option-arity hook | `option` — the option word as written (`-errorstack`); `option-index` — its 0-based index in `words`; `option-value-start` — index of the first value word, i.e. `option-index + 1` |

Every other family reads only the keys above; `const_fold_versioned` in
particular needs nothing beyond `tcl-version`, which is always present.

### When a hook runs

**Normative.** `const_fold`, `const_fold_versioned`, and the option-arity
hook are invoked **only when every word's `kinds` entry is `literal`**;
every other family states its own precondition in the verb table below.
A loader that calls a fold body on a call carrying a dynamic word is
wrong, not merely imprecise.

The fold callbacks are reached from `ConstSubstCtx::fold_at_depth`
(`rust/tcl-lowering/src/const_subst.rs`), whose first act is
`literal_words_at_depth`, which bails — no fold at all — if any word is
not a single clean literal token. Because the DSL's own convention is
that a non-literal word arrives as the empty string, a fold body that
never consults `kinds` would otherwise fold `string length $x` to `0`,
`string range $s 0 1` to `""`, and `string map $m abc` to `abc`. With the
sentence above, all three bodies in
[`string.tclspec`](string.tclspec) are sound exactly as written;
without it, all three are unsound. **No fold body should re-check
`kinds` itself** — the precondition is the loader's, stated once, rather
than a guard every author must remember.

The option-arity hook's precondition is the same sentence but splits in
two on the way through, and the split is worth pinning because it is what
the shipped consumers do:

- Its **`consume N`** is a syntax fact the option scanner needs for every
  call, literal or not, so a non-literal call does not run the hook and
  takes the option's declared fallback span instead — `-arity {Fixed N}`
  when the row states one, otherwise one word. That fallback is what
  `errorstack_value` itself returns for any present word, so for `return`
  the split is behaviour-preserving; an option whose *word count* is a
  function of dynamic content cannot be a pack option and is a
  contribution.
- Its **`-invalid MESSAGE`** is discarded unless every value word it
  covers is literal. That half is not a design choice: `w141_hook_hit`
  (`rust/tcl-diagnostics/src/analyser/diagnostics/security.rs`)
  already skips the hook outright when any value word contains `$` or
  `[`, precisely so a content check never fires against a word whose
  content is unknown.

An unversioned `const_fold` body inherits the hook VM's Tcl semantics
while the target profile may be anything from 8.4 to 9.1, so a third
rule falls out of the same place: **an unversioned fold body must be
version-invariant over the inputs it accepts**, and the equivalence gate
runs per dialect. The `string` port is what this rule is drawn from —
its `length` / `map` / `range` bodies all guard on `string is ascii`
precisely to stay inside the range where 8.x and 9.x agree, and
`string is` stays `-native` because it is version-aware by nature.

### Outputs: the emitter protocol

**Every hook's own return value is ignored.** Each family injects one to
six verbs; calling none is an abstention. One protocol for every hook
family, so "what does silence mean" has one answer per family and it is
always the conservative one.

| field | verbs | silence means |
|---|---|---|
| `arg_role_resolver` | `role IDX ROLE` | no roles (fall back to `arg_roles`) |
| `command_prefix_resolver` | `prefix IDX {Exactly N}` | no prefix positions |
| `script_timing_resolver` | `timing IDX SameInvocation\|Deferred\|ReferenceOnly` | no timing override (fall back to the exact option timing, then the invocation-wide default) |
| `const_fold` / `const_fold_versioned` | `fold VALUE` | no fold |
| `taint_sink_gate` | `sink-applies`, `sink-suppressed` | **the sink applies** |
| `context_gate` | `reject MESSAGE` | the call is allowed |
| `literal_argument_validator` | `invalid -index N -subject S -reason … -allowed {…} ?-replacement V?`, `abstain REASON` | valid |
| `clause_shape_check` | `missing-expr ?after?`, `missing-body after`, `extra-words first` | the shape is accepted |
| `constraints` | readers `option-present OPTION`, `option-value OPTION`, `literal N`, `arg-count`; emitters `invalid SLOT MESSAGE ?-conflict?`, `abstain` | no report |
| option-arity hook (`-arity-hook`) | `consume N ?-invalid MESSAGE?` | consume one word |
| `state_transitions` `resolver` | `alias LOCAL TARGET ?-level LEVEL?`, `namespace-variable NAME` — word indices | no transitions |

The `state_transitions` resolver is the one family whose verbs name words
rather than values: `alias 1 0 -level 2` says the word at 1 names a local
bound to the variable the word at 0 names, in the frame the level word at
2 selects (`upvar`'s fact), and `namespace-variable 0` says the word at 0
names a current-namespace variable the call binds locally (`variable`'s).
The host reads each index against the call's own words, so a fact naming a
computed word abstains and widens the variable-cell domains instead of
naming a cell, and a fact naming a word past the call names nothing. No
verb reaches the command-binding, interpreter, object-dispatch or trace
families — those decide binding and realm identity, which is the compiler's
own proof — so a body that calls `command-binding` raises `invalid command
name` and states nothing.

Returning early (`return`) is the ordinary way to abstain, which is why
the emitter protocol beats returning a value: `if {…} return` reads
naturally and cannot be confused with "folds to the empty string".

### The option-arity hook

Its calling convention differs from the nine property hooks in exactly
one way: the Rust signature is `fn(args: &[&str], start: usize)`
(`OptionValueHook` in `rust/tcl-registry/src/hover.rs`), so a uniform `{words ctx}` would
throw away the `start` the body needs. The fix is `ctx`, not a third
parameter:

- `words` **is** `args` — the call's argument words after the command
  name, unchanged from every other family. Note that this is the *whole*
  argument list, not the option's value slice: the hook is free to look
  before and after its own option, which is what lets one option's span
  depend on a preceding flag.
- `ctx`'s `option-value-start` **is** `start` — the index in `words` of
  the first value word. `option-index` (`start - 1`) and `option`
  (the option word as written) are supplied alongside it so a body never
  recomputes either; the caller always knows both
  (`OptionSpec::value_span` derives `start` from `flag_idx + 1`).
- The emitter verb is `consume N ?-invalid MESSAGE?`, and silence
  consumes one word. `consume 0` is how the shipped hook reports a
  missing value: it is *not* an abstention, because a hook that emits
  nothing still consumes one.

[`return.tclspec`](return.tclspec) is the port. The whole family
exists for the `-errorstack` shape — a *fixed* one-word span whose
**content** needs checking — so its body never varies the span at all;
it emits `consume 1` three ways and `consume 0` once. Two notes:

- The sandbox has no `catch`, so the Rust's `split_list_raw` →
  `Ok`/`Err` split is written as `string is list`. The two agree on
  which words are lists, and `string` is on the whitelist.
- The three messages are carried verbatim from the `.rs`. They are user
  visible (W141), so an equivalence gate compares them as data, not as
  behaviour.

### Error means abstain

Any error raised inside a hook body — a bad index, a malformed list, a
budget overrun — is an abstention. It is logged once per hook per pack
load and never reaches a diagnostic on the user's code. This is what lets
`string range`'s folder be three lines: a malformed index makes `string
range` raise, and raising is exactly the `None` the Rust returns.

### Purity and the sandbox

A hook body is evaluated in `tcl-vm` with only a whitelist exposed:
`set`, `expr`, `if`, `while`, `for`, `foreach`, `switch`, `return`,
`break`, `continue`, `incr`, `lappend`, `lassign`, `list`, `lindex`,
`llength`, `lrange`, `lreplace`, `lsearch`, `lsort`, `join`, `split`,
`string`, `format`, `scan`, `regexp`, `regsub`, `dict`, `binary`, plus
the family's emitter verbs. No `open`, `exec`, `source`, `socket`,
`after`, `interp`, `uplevel`, `upvar`, `trace`, `namespace`, `proc`,
`rename`, `info`, or `subst`. A hook has a step budget and a wall-clock
cap; exceeding either is an abstention.

The whitelist alone once left one door open: `set`, `incr`, `lappend`,
and `lassign` can still write a `::`-qualified or namespace name with no
`global` needed, and the VM's own bootstrap seeds `::env`,
`::tcl_platform`, `::tcl_library`, and `::auto_path`. `Engine::confine_stores`
closes both: every store, array creation and unset whose name resolves
outside the running body's own activation is refused as an ordinary Tcl
error (an abstention, same as any other), and the host-seeded globals are
removed for the
confinement's duration, so a read of one is a decline too, never the
analysing machine's own environment leaking into an answer about the
analysed program
([value-evaluation.md](../compiler/value-evaluation.md) § *Per-evaluation
state: writes outside the activation are denied*).

Hooks run per call site, so they are the one part of a pack whose cost is
not "identical to compiled-in". Shipped packs keep native pointers, so
only pack-declared commands pay it, and the answer is memoisable by
(command, word-shape) — the key spec-packs.md's hot-path budget assumes.
The body is compiled to bytecode once at pack load, not per call.

## Clause grammars, declaratively

`clause_shape_check` exists because `if`'s grammar is not a `min..=max`
range. It is, however, perfectly regular, and the manpage already writes
it down. So the DSL writes the manpage, as the registry's own descriptor
(`ClauseGrammarSpec`, `rust/tcl-registry/src/clause_grammar.rs`):

```tcl
clause_grammar {
    head            {Expr ?then? Body} -timing selected
    repeated elseif {Expr ?then? Body} -timing selected
    tail     ?else? {Body}             -timing selected
    default_clause tail -final-only
}
```

One row per statement:

- **`head {slots} ?flags?`** — the mandatory leading clause, matched
  *positionally*. Its slots are never keyword-matched, which is why `if
  else {a}` is a well-formed `if` whose condition is the bareword `else`
  — the behaviour `IfConditionCallback` has. A grammar whose first words
  are a group (`foreach`) declares no head.
- **`repeated KEYWORD {slots} ?flags?`** — zero or more clauses, each
  introduced by that literal word (role `Keyword`).
- **`once ?KEYWORD? {slots} ?flags?`** — exactly one clause. A keywordless
  `once` row is entered positionally, in declaration order — `for`'s test
  and `next` script.
- **`group N ?flags?`** — the keywordless binder groups of a loop: the
  stride and the excluded trailing words are `repeat` layout `N`'s, which
  the row cites and never restates. At least one whole group is required.
- **`tail ?KEYWORD? {slots} ?flags?`** — at most one clause, last. A bare
  `KEYWORD` requires the word; `?KEYWORD?` makes it optional, which is
  what allows `if`'s implicit trailing body.
- **`fallthrough_body WORD`** — a selected clause whose body is `WORD`
  runs the next clause's body (`try`'s `-`).
- **`default_clause ROW|tail ?-final-only?`** — the clause that runs when
  no earlier one is selected (`if`'s final body), by row index or `tail`.
- **`selection first-match|all`** — whether one call selects the first
  matching clause (the default) or runs every clause present (a loop).
- Inside a slot list, a bare word is an `ArgRole` name, `?word?` is an
  optional noise keyword, and `{ROLE optional}` is a slot that may be
  absent (`catch`'s result words). A clause uses six roles: `Expr`,
  `Body`, `LoopVarList`, `Pattern`, `Keyword` (the noise words) and
  `Value`.
- Row flags: **`-timing selected|always|per-iteration|init|next|protected`**
  (when the clause's body runs; `selected` when absent),
  **`-pattern completion-code|error-code-prefix`** (the handler vocabulary
  of the row's `Pattern` slot), **`-conditional`** (the row's
  `LoopVarList` slots bind only when a runtime data condition holds),
  **`-optional-keyword`**, and **`-available V`** (the row's releases).
  `clause_grammar { … } -available V` gates the whole grammar.

`try` in full:

```tcl
clause_grammar {
    head {Body} -timing protected
    repeated on   {Pattern LoopVarList Body} -timing selected \
                                             -pattern completion-code
    repeated trap {Pattern LoopVarList Body} -timing selected \
                                             -pattern error-code-prefix
    tail finally  {Body} -timing always
    fallthrough_body -
    selection first-match
}
```

**Normative — where keywords match.** A `clause_grammar` keyword is
matched **only at a clause boundary and at a `?noise?` position**; every
other slot is filled positionally and consumes whatever word is there,
including one spelled like a keyword. `if 1 a
elseif else b` is the row that proves it — the `else` is the `Expr` slot
of the `elseif` clause, matched positionally *inside a repeated clause*,
and the call is well-formed. Reading it any other way makes the tail
keyword win and turns a valid `if` into a shape error. The one-line
version an implementer can test against: at each step the walk asks
"does a clause start here?", and only that question ever compares a word
against a keyword.

From that one declaration the registry derives **both** hook behaviours,
walking the call once:

- the argument roles — each keyword and noise word as `Keyword`, each
  `Expr`, `Body` and pattern-language `Pattern` slot as its role (a
  binder list, a handler's pattern and a fall-through body are clause
  facts, read from the plan's clauses), and
- the structural defect — `MissingExpr{after}` for an absent `Expr` slot,
  `MissingBody{after}` for any other absent slot, `ExtraWords{first_extra}`
  for anything past the tail.

The shipped grammars are the same descriptor — `if`, `try`, `catch`,
`for`, `while`, `foreach`, `lmap`, `dict for` / `dict map` / `dict
update`, `array for` — and walked against `if_.rs`'s retired test matrix
the grammar agrees case for case, including the two subtle rows (`if else
{a}` is valid; a bare trailing body needs no `else` but nothing may follow
it). `STRUCTURALLY_CHECKED_ARITY` is *not* implied: it is the opt-in that
makes the walk's defect the command's arity diagnostic (`if`'s E004),
where `try` and the loops keep an ordinary arity range.

Case lists are the other clause shape and stay a separate field, because
they are a *value* (`{pattern body …}` inside one word) rather than a
word grammar. `case_list switch` names the shipped descriptor;
`case_list { … }` spells out every plain-data field of the descriptor,
which is what a private Expect-like command needs. The command-level
switches that pick the match mode, fold case, or end the option run are
not descriptor fields: each is the command's own `option` row, declaring
its effect (`Selects(Selection(…))`, `Selects(CaseSensitivity)`,
`EndsOptions`), and the five retired rows (`exact_option`, `glob_option`,
`regex_option`, `nocase_option`, `end_options_option`) load with a notice
and change nothing. (No count here on
purpose: a number in prose drifts, and this one had — it said nineteen
against eighteen elsewhere and twenty-two in the struct. The property is
pinned by `case_list_rows_author_every_descriptor_field_issue_2140`
instead.)

## Derivations, exactly

A derivation keyword replaces a hook with a rule the loader runs over
data the spec already declares. That makes each one a **claim about the
Rust it replaces**, so each has its behaviour written down normatively.

**`arg_role_resolver from-manufacturers`.** The rule is: look
`words[0]` up in **this spec's own `manufacturer` rows**; if it names one
and that row has a `-definition-body-at N`, emit `role N Body`, provided
`N` is a valid index into the call's arguments; otherwise emit nothing.
Three details are load-bearing and none is negotiable:

- **`words[0]` only.** The manufacturer keyword is the first argument
  word, never searched for elsewhere in the call.
- **`Body` only.** `-names-instance-at` and `-constructor-args-from` are
  read by other consumers and contribute **no** role here. A derivation
  that also emitted a role for the instance name would be a different
  (and wrong) resolver.
- **Bounds-checked.** `oo::class create` with no body word emits nothing
  rather than a role pointing past the end.

That is `oo_class_arg_roles` (`rust/tcl-registry/src/commands/tcl/oo_class.rs`)
exactly: `args.first()` → `manufacturer(word)` → `definition_body_at` →
`(body < args.len())`.

**`state_transitions … resolver from-frame-effect`.** The rule is: read
the command's own `frame_effect`; take the level word from its
`-level-word` policy; then walk the remaining words as the `-layout`
says — `AliasPairs` is the one layout that states alias facts, so any
other (or no `frame_effect` at all) leaves nothing to derive, a notice,
and no resolver. A subcommand's `from-frame-effect` reads its command's
frame effect, and either may be written first. Two policies must be
pinned because they are where an implementation would silently differ
from the shipped resolver (`upvar_state_transitions` in `upvar_.rs`,
which states an alias with an unknown subject instead):

- **A dynamic level word aborts the whole derivation** — zero alias
  transitions for the call, not "assume the default frame".
- **A dynamic member of an alias pair skips that pair and continues** —
  the pairs after it still produce transitions.

Each abstention widens the variable-cell domains for the word it could
not read, which is the resolver contract every pack-declared
`state_transitions` resolver keeps
(`tcl_registry::state_transition::alias_pairs_resolver`).

**`clause_grammar`.** Derives both `arg_role_resolver` and
`clause_shape_check` — the registry walks the declared descriptor, so
neither is installed as a hook; its own normative rule (where keywords
match) is stated above.

**Derivation requires equivalence.** Each keyword above asserts that a
data-driven rule reproduces a native function. The fidelity table identifies
examples that depend on this validation. For `oo::class`, the native resolver
reads `TCLOO_GRAMMAR.manufacturers`, while the example's descriptor names
`TCLOO_ROOT_CLASS_MANUFACTURERS`. These tables differ on `new`'s visibility;
the derived argument roles require their keyword and body-index projections
to agree. The loader must compare those projections and reject a mismatch.

## Load policy

- Unknown property words, unknown flags on a known row, unknown trait /
  role / colour / hook names: **dropped with a logged notice**, the rest
  of the spec loads. New server + old pack works; old server + new pack
  degrades.
- A pack may **name** any of the closed native-hook catalogues
  (`lowering_hook`, `codegen_hook`, `inline_codegen_hook`,
  `analyser_hook`, `return_type_hook`, `semantic_operation`, `bpf_op`) —
  bucket 2 of
  spec-packs.md's hook plan: a pack reuses named hooks, it cannot add to
  them. Naming a *lowering* hook is reported at load, since it changes how
  the compiler translates the command rather than what the editor knows
  about it. A *codegen-axis stamp* — `codegen_hook`, `inline_codegen_hook`,
  or `semantic_operation {Intrinsic …}` — goes further: it survives only on
  a bundled pack's command whose `alias_of` names the shipped builtin that
  carries it, and the load drops it everywhere else with a warning naming
  the provenance and the target (the stamp rejection rule); a stamp in a
  window is the same stamp, held to the same rule and dropped from the windows
  when refused. A pack a
  package ships, beside its `tclpkg.tcl`, is narrowed further by how far the
  package sits from the workspace root: a transitive or development
  dependency's pack also loses `alias_of` and a `runtime_backing`, each with
  a warning naming the tier (the capability gate).
- `command NAME -override { … }` claims a name a shipped spec already
  has; without it, shipped wins and the collision is reported. An
  override keeps the shipped command's security facts and its
  compiler-side identity — the two codegen hooks, `lowering_hook`,
  `analyser_hook`, `semantic_operation`, `state_transitions`,
  `native_lowering`, `bpf_op` and `runtime_backing`, with the windows beside
  the four stamps — wherever the shipped command has one, and gives no notice
  that it did. A command that ships a stamp, plain or in a window, leaves its
  override no window of its own.

## What a pack cannot author

Three kinds of field are **excluded** outright, and two more are
**reference-only**. Every one is in the coverage matrix with its reason;
the summary is:

| field(s) | why not |
|---|---|
| `completion` | a compiler proof obligation, not a description of the command. See the rationale below. |
| `dispatch_dependencies` | specialisation-proof machinery whose meaning is defined by the optimiser; `fields.md` itself says "leave unset". |
| `data_collection`, `bpf_op` | shared named descriptors, referenced by name — the boundary spec-packs.md's bucket 2 draws. `data_collection`'s descriptor is paired with protocol machinery outside the registry; `bpf_op` is a closed compiler catalogue. |
| the `resolver` of `world_effects`, and the non-alias facts of `state_transitions` | a function producing typed effect or transition facts. `world_effects`' resolver is `-native`, `none`, or a derivation keyword, and `world_effects_value` still reads only the `composition` row, excluding unsupported semantic rows with a notice. `state_transitions` loads every row, and its `resolver` may be a body — but that body states variable-cell alias facts only; a command-binding, interpreter, object-dispatch or trace fact stays `-native` ([`spec-packs.md`](../registry/spec-packs.md) § What a pack still cannot say). |
Unsupported or invalid semantic rows cannot become an empty effect or transition
descriptor. They exclude the command from strong analysis with a semantic notice.

### Why `completion` is excluded and `const_fold` is not

`const_fold` is authorable, written in Tcl by hand, and can be *more*
wrong more easily; the asymmetry:

- **A wrong fold is a wrong value in one expression.** It is bounded by
  the call site, it is observable by running the corpus-output
  equivalence gate, and every consumer downstream of it is still
  operating on a well-formed program. The mitigation is a test, and the
  DSL provides one.
- **A wrong `completion` is a wrong control-flow graph.** It tells the
  compiler which edges leave the command — whether the block can fall
  through, whether a loop can exit here, whether the code after it is
  reachable at all. Get it wrong and the CFG is structurally false, so
  every later pass reasons about a program that does not exist: DCE
  deletes live code, the optimiser reorders across an edge that is real,
  the analyser reports on branches that cannot run. There is no output
  to diff, because the damage is to the shape of the analysis rather
  than to a value in it.
- **`fields.md` already says "leave unset"** for the same reason it says
  it of `dispatch_dependencies`: unset means "assume anything", which is
  always sound. An authored value can only ever *narrow* that, and
  narrowing is the unsound direction.

So the exclusion is not "completion is hard" — it is that completion is
the one field where the conservative default is free and the
non-default is a claim only the compiler can check. What a pack *can*
still say about the standard codes is the **traits**, which stay
authorable and are paired in two directions: `BREAKS_LOOP`,
`CONTINUES_LOOP`, and `CATCHABLE_THROW`
(`Traits` in `rust/tcl-registry/src/traits.rs`) go on the command that
*performs* the non-normal completion — `break` carries `BREAKS_LOOP`
(`rust/tcl-registry/src/commands/tcl/break_.rs`) — and
`HAS_LOOP_BODY` goes on the command that *accepts* one, such as
`foreach`. Between them a pack can describe break/continue/raise
without touching `CompletionDescriptor`. A library-defined code —
`struct::tree`'s `return -code 5`, meaningful only inside its own `walk`
body — fits neither half: there is no way to pair a custom code to the
one command whose body legitimately accepts it. That is recorded as a
known limit below rather than papered over.

### Definer grammars and scoped bodies

`definition_body` and `body_scope` are **authorable**, inline or as a
`descriptor`; [`snit-type.tclspec`](snit-type.tclspec) is the port that
designed the form.

`definition_body NAME` still names a shipped grammar (`tcloo`,
`tcloo-configurable`, `snit`, `snit-widget`, `itcl`) — that is what
every core port does. `definition_body { … }` and
`descriptor definition_body NAME { … }` spell one out. The block's rows
are `DefinitionBodyGrammar`'s own fields — the listing below is the
**grammar**, with `?…?` marking optional flags and `A|B` alternatives, so
it is not itself a loadable block; the loadable one is the snit port:

```tcl
definition_body {
    family Snit                  ;# TclOo | Snit | Itcl | JimClass | SpecTcl | SslicTcl
    member method     -roles {0 Name 1 ParamList 2 Body} \
                      -effect {callable -receiver instance -role method}
    member constructor -roles {0 ParamList 1 Body} -words 2 \
                      -effect {callable -receiver instance -role constructor}
    member forward    -roles {0 Name 1 CommandName} -words 2.. -effect forward
    member classmethod -roles {0 Name 1 ParamList 2 Body} -words {1..3 -step 2} \
                      -effect {callable -receiver type-object -role method}
    member superclass -all-refs Class -slot Set -effect {relation superclass}
    member variable   -all-vars -slot Append -dedup -effect {state-declaration per-instance}
    member property   -kind FlagKeyed -dialects tcl9.0+ -effect configuration
    member self       -kind Wrapper -block-body -roles {0 Body} -effect configuration \
                      -shift {-receiver type-object}
    member export     -all-refs Method -visibility Exported -effect visibility
    member renamemethod -all-refs Method -retracts FirstArgument -effect retraction
    member typeconstructor -roles {0 Body} -effect {init-script -timing at-definition}
    member option     -effect {state-declaration option}    ;# keyword-only
    member_option method 1 -export -role Option -visibility Public -dialects tcl9.0+
    implicit_vars {self selfns type options}
    implicit_receiver_vars {self}
    member_body_namespace_path {::oo::Helpers}
    builtin_type_methods {info destroy}
    builtin_object_method cget ?-unexported? -receiver AnyObject|ClassObject -detail {…}
    builtin_terminating_methods {unknown}
    member_body_command install -detail {…} -binds-handle {-name-from {Word 0} -class-from {Word 2} -keyword {1 using}}
    bare_word_construction ?-hint-values {…}? ?-hint-prefixes {…}?
    dynamic_method_dispatch
    manufacturer create ?-unexported? ?-names-instance-at N? ?-definition-body-at N? -constructor-args-from N
    unknown_dispatch_method unknown
    property_accessor_methods {configure}
}
```

Six notes:

- **Every `member` row states its `-effect`** — what the member declares,
  in the member-effect vocabulary
  (`docs/design/compiler/registry-consumer-contracts.md` § *The
  member-effect descriptor*): a callable on the instances or the type
  object, a forward, state, a relation, a visibility change, a
  retraction, a definition-time script, or configuration. A row without
  one is dropped with a notice. A `callable`, `forward` or `init-script`
  slot left unwritten is the first `-roles` position typed `Name`,
  `ParamList` or `Body` (a forward's prefix: `CommandName`, then
  `CommandPrefix`), so the usual row writes only its receiver and role.
- **`-words` is the member's word count** (`MemberSpec::word_count`):
  how many words follow the keyword, spelt as the `arity` row's shape
  (`2`, `2..`, `{1..3 -step 2}`). The `member_option` word is not
  counted, and a slot's leading operation word brings its own count
  (`-clear` takes none). A row without it is not counted; a wrapper's
  inner member is counted instead. The analyser reports E002/E003 (E005
  for a stepped count) on the member keyword, as it does for a command.
- **A wrapper's `-shift`** says what it does to the member it wraps:
  `-receiver type-object` moves it to the class object (`self`),
  `-visibility private|unexported|public` declares its visibility
  (`private`, itcl's access modifiers). The wrapper's own effect is
  `configuration`.
- **`-roles {N ROLE …}` is the field.** `MemberSpec::arg_roles` is a list
  of (index, role) pairs, which is what spells snit's `onconfigure -option
  valueVar BODY`, whose roles sit at 1 and 2 with index 0 carrying none.
- **`builtin_object_method` is a row, not a name list.** Each entry
  carries a visibility and a receiver as well as a name, and the
  visibility decides which dispatch spellings reach it (`my variable v`
  works, `$obj variable v` does not). `?-unexported?` is spelled exactly
  as on `manufacturer`.
- **`bare_word_construction`'s hint is data.** It is the one function
  pointer in `DefinitionBodyGrammar`, and reading it
  (`bare_word_construction_hint` in `definer.rs`) it is an exact-word set plus a prefix set —
  `%AUTO%`, or a leading `.`. A family whose hint is not that shape
  keeps `-native`.
- **`member_option` is a sibling row.** It is the one `MemberSpec`
  field the snit grammar does not exercise (`optional_argument`); its
  witnesses are the shipped TclOO rows `method ?-export|-private|-unexport?`
  and `definitionnamespace ?-class|-instance?`, and the `SpecTcl`
  document's `command NAME ?-override?`. Keyed by the member keyword and
  the fixed position, one row per accepted spelling, so option-bearing
  members stay rows rather than growing a nested block. Every shipped
  grammar, spelt out inline this way, reloads as itself — the studio's
  round-trip gate checks each.

`body_scope` takes the same treatment, one level smaller —
`ScopedCommandEnv` is four fields and `ScopedCommand` is six:

```tcl
descriptor body_scope report-style {
    name {report style definition}
    include_sibling_definitions
    allow_unknown_commands no
    command top {
        arity 1..2
        detail {…}
        allow_unknown_subcommands no
        subcommand set { arity 1  detail {…} }
        subcommand get { arity 0  detail {…} }
        hover { … }
    }
}
```

Inside a `body_scope` block, `command` is a scoped-command row rather
than a pack-level command declaration — the same context rule that makes
`method` a member row inside `object_class`. Its nested `subcommand`
blocks are ordinary `subcommand` bodies, reused unchanged, because
`ScopedCommand::subcommands` really is `&[SubCommand]`.

`body_scope` is **spelled, not ported**: its shape is read off the two
shipped environments (`REPORT_DEFSTYLE_ENV` and `TCLPKG_MANIFEST_ENV`,
`rust/tcl-registry/src/scoped.rs`), and the fidelity table records it as
such.

## Spelling rules

**The schema key is the property word — except for row lists.**
spec-packs.md promises "that key is the DSL property name". Held for
every scalar field, which is where new fields land. A field holding a
list of rows instead gets a **singular row statement** (`options` →
`option`, `subcommands` → `subcommand`, `forms` → `form`,
`side_effects` → `side_effect`, `setter_constraints` →
`setter_constraint`, `repeated_args` → `repeat`, `manufacturer_methods`
→ `manufacturer`, `option_constraints` → the four `option_*` relation rows,
`oo_context_facts` → `oo_context_fact`, `sub_subcommands` →
`sub_subcommand`, `versioned_arg_values` → `versioned_arg_value`), and a
new field on a *row type* becomes a new flag on that statement — so the
tolerance rule still works in both directions.

**Per-index facts are one row, not six tables.** `arg N -role … -type …`
merges six schema keys.

**Emitter verbs, not return values.** A returned dict would make
abstention (`{}`) look exactly like an empty answer; the verb form makes
falling off the end the safe default.

**One protocol for every hook family, and abstention is per-field
conservative.** A uniform "no answer = no opinion" would be wrong for
`taint_sink_gate`, where silence must keep the security finding alive;
silence is defined per field in the table above.

**Descriptors are declarative wherever they are plain data.** Most
`RustExpr` fields in the studio schema are plain data: `frame_effect` is
two closed enums, `event_requires` eight scalars, `case_list` every field of its descriptor,
`binds_handle` three, `defines_symbol` four, `byte_array_payload` two.

**Derived hooks beat written hooks.** `if`'s two hooks come from
`clause_grammar`, `oo::class`'s role resolver from its `manufacturer`
rows, and `upvar`'s state-transition resolver from its `frame_effect`.
Each derivation is an explicit one-word opt-in (`from-manufacturers`, `from-frame-effect`), never an implicit
consequence of declaring something else — a spec that silently grows
behaviour when you add a row is worse than one that makes you say so.

**Brace-quoted prose, with a known sharp edge.** Prose and examples are
braced words, so backslashes and `$`/`[` are literal and newlines
survive. The edge: a braced word must have balanced braces. Text with a
lone `{` needs the quoted form and a backslash — ordinary Tcl quoting,
but it is the one place the format will bite an author writing about
Tcl syntax.

**Newlines in a braced word are significant, and the loader does not
reflow.** The value of a braced word is *every byte between its braces*,
verbatim: leading and trailing newlines, interior blank lines, and the
author's indentation are all part of the string. Nothing is stripped,
joined, dedented, or wrapped. The equivalence gate compares the loaded field with the
compiled `&'static str` **byte for byte**, so a wrap-happy author who
breaks a long `description` across two lines to fit 80 columns has
changed the value and will fail the gate — the DSL cannot tell that
newline from a deliberate one. Two consequences worth stating
explicitly:

- **Prose is one long line, or it is not the same string.** Every ported
  `description` / `detail` / `returns` in this directory is a single
  physical line, however long, because its `.rs` original is.
- **Repeated `example` rows join with a single `\n`.** A spec whose Rust
  `examples` string separates its examples with a *blank* line therefore
  writes them as one braced block rather than three rows —
  [`return.tclspec`](return.tclspec) is the worked case, and says
  so at the site.

An author who wants soft-wrapped source can still have it: the escape is
ordinary Tcl line continuation inside a *quoted* word, which is a
different (and lossier) spelling, not a second meaning for braces.

## Fidelity of the ports

What each port loses, if anything, against its `.rs`.

| port | fidelity | what is missing |
|---|---|---|
| `lsort` | **complete** | — |
| `foreach` | **complete** | the retired role resolver became the shipped clause grammar, and the port declares the same one: a group row citing the `repeat` layout and the body tail |
| `switch` | **complete** | — |
| `if` | **complete, and smaller** | two hook functions (~110 lines of Rust) became a four-row grammar — in the shipped spec too; the walk agrees with the retired `walk_if` on its whole test matrix |
| `string` (4 subcommands) | **near-complete** | `string is`'s `const_fold_versioned` stays `-native`. Its Rust is a version-aware classifier (per-class availability floors, 8.x/9.x magnitude caps, radix prefixes, digit separators, ambiguous-form bail-outs); a Tcl body would be a re-implementation, not a port. `length` / `map` / `range` port fully — but see the note below. |
| `oo::class` | **partial** | Typed `CommandBinding::Define` and `ObjectDispatch::Create` resolver facts remain native. Composition, argument shape, widening, effect coverage and commit are authorable data; missing native resolver ids cannot establish those strong facts. Argument roles derive from `manufacturer` rows: the keyword and body-index projections of `TCLOO_GRAMMAR.manufacturers` and `TCLOO_ROOT_CLASS_MANUFACTURERS` must agree. Their differing `new` visibility does not itself supply equivalence. |
| `uri::geturl` + `http::geturl` | **complete** | — |
| `HTTP::header` | **complete** | including the shipped spec's `credential_arg 2` on `insert`/`replace`, carried verbatim. Design review verified it is **not** an off-by-one: the W310 consumer (`security.rs::emit_w310_hardcoded_credentials`) indexes with the *subcommand word at 0* (`args[0]` = `insert`, `args[1]` = header name, `args[2]` = value), so `2` is the value slot as consumed — the schema help text's "index after the subcommand word" is the erroneous half. A loader must store this field verbatim, **not** re-base it to after-subcommand coordinates |
| `upvar` | **near-complete** | `state_transitions.resolver` becomes `from-frame-effect`. That is a *derivation claim*, not a transcription: it asserts that the alias facts `upvar_state_transitions` produces are exactly determined by `AliasPairs` + `Upvar` (the dialect-aware level word: leading-word probe in 8.4 and 8.5, count parity from 8.6). On literal words they are; on a computed word the derivation takes the two abstentions pinned under "Derivations, exactly", where the shipped resolver states the alias with an unknown subject — the derivation widens instead, which is the pack contract. |
| `snit::type` + `SNIT_GRAMMAR` | **complete** | all 14 `DefinitionBodyGrammar` fields, 15 member rows, 6 built-in object methods, the `install` member-body command with its handle binding, and the single `create` manufacturer, transcribed field for field. The one field that is a function pointer in the Rust — `bare_word_construction_hint` — becomes data (`-hint-values {%AUTO%} -hint-prefixes {.}`), which is a transcription of a two-clause boolean, not a derivation. Deliberate omissions, each equal to the Rust default: `member_body_namespace_path` (`&[]`), `builtin_terminating_methods` (`&[]`), `unknown_dispatch_method` (`None`), `property_accessor_methods` (`&[]`). `snit::widget` / `snit::widgetadaptor` are **not** ported: they carry `SNIT_WIDGET_GRAMMAR`, a second constant differing in `implicit_vars` and `member_body_commands` only. |
| `return` | **complete** | including the option-arity hook: `errorstack_value`'s four outcomes port one-for-one, with `string is list` standing in for `split_list_raw`'s `Ok`/`Err` because the sandbox has no `catch` (the two agree on which words are lists). `arg_role_resolver` and `context_gate` are Tcl bodies; `lowering_hook` / `inline_codegen_hook` stay `-native`, which is the closed-catalogue rule, not a loss. The three-example `examples` string is one `example` block, not three rows — see the newline rule. |

**The const-fold porting hazard.** A Tcl hook body inherits the *hook
interpreter's* Tcl semantics, and the registry's folders deliberately
under-approximate Tcl. `const_fold::split_list` is documented as a
fold-safety splitter that bails on any backslash or bare brace so the
optimiser only folds provably-simple lists; a Tcl body using `llength` /
`string map` gets the real, more permissive list grammar and would fold
*more* than the shipped folder does — changing optimiser output while
looking like a faithful port. `string map`'s port re-adds the backslash
guard by hand and says so in a comment. A residual gap remains for a
mapping containing a mid-word `"` or brace (`a"b X`, `a}b X`,
`a{b}c X`): Tcl's list grammar takes those literally, while
`split_list`'s bare-word scan bails on any of `\` `{` `}` `"`
(`split_list` in `const_fold.rs`), so the Tcl body folds calls the shipped folder
abstains on. Any equivalence gate must therefore
compare *folder outputs over a corpus*, not just spec fields; this is the
one place where "the DSL says the same thing" is not the same as "the DSL
does the same thing".

## Rules the field shapes impose

- `object_class NAME ?-superclass {…}? ?-allow-unknown? ?-method-prefix-matching Enabled|Strict? { method … }`
  — the scalar fields ride on the statement, and `NAME` is `class_name`,
  which is *not* always the command name (a factory command may
  manufacture a differently-named class). Method matching defaults to
  `Strict`; `Enabled` requires evidence that the runtime accepts unique
  prefixes.
- An option's lifecycle is `-introduced` / `-deprecated` / `-retired` /
  `-deprecation-fix`, on the *library's* version axis, not Tcl's.
- Mutual exclusion is `option_conflict {-a -b}` rows; a requirement is
  `option_requires SUBJECT {TERM …}`, with `option_requires_one_of` and
  `option_forbids` beside it. All four are checked natively.
- There is no per-argument prose: no field on `CommandSpec` or
  `SubCommand` holds it. Argument documentation reaches the user through
  `synopsis` (inlay parameter names, signature help) and `hover`'s
  `description`.
- One `synopsis` per subcommand or method (`SubCommand::synopsis` is one
  string); the repeatable row lives inside `hover`, where
  `HoverSnippet::synopsis` really is a list.
- **A class command's constructor shape lives on `subcommand create` /
  `subcommand new`**, not on the class command: word 0 of `Resistor new
  name np nm` is `new`. The class command takes `arity 1..` (a method
  word plus its arguments) and `allow_unknown_subcommands`, and the
  `manufacturer` rows say which word names the instance
  (`-names-instance-at`) and where the constructor's own arguments begin
  (`-constructor-args-from`) — the shape `rust/tcl-lib-ticklecharts/src/lib.rs`
  uses.

## Known limits carried forward

Things the design cannot say, kept as a register so they are not
rediscovered as bugs. Each is real, each is grounded in a corpus
exemplar or a shipped struct, and none blocks the freeze.

| limit | evidence | why it is a limit |
|---|---|---|
| Per-flag-combination return typing | tarray column search: the returned representation depends on which *combination* of mode/shape flags is present | `return_type` is one value per command/subcommand and `refine` splits by form, not by flag combination. `return_type_hook` answers exactly this shape for the core commands that need it (`lsearch`'s three interacting switches), but a pack can only *name* a catalogue hook, not add one — so a library's own flag algebra still has no spelling |
| Library-defined completion codes | `struct::tree::prune`'s `return -code 5`, meaningful only inside `struct::tree walk`'s body | `completion` is excluded, and the authorable traits name only break/continue/raise. Nothing pairs a custom code to the single command whose body accepts it, the way `HAS_LOOP_BODY` pairs with `BREAKS_LOOP` |
| Method-scoped taint sinks | SpiceGenTcl's `Batch::runAndRead` — an `exec` inside a TclOO instance method | `taint_code_sink_args` / `taint_network_sink_args` are command-only fields; the methods that actually spawn processes are `SubCommand`-shaped and cannot declare them |
| Embedded-language naming beyond the closed catalogues | tDOM's XPath argument; ticklecharts' JS/G6 fragments | `pattern_type` and `format_string_type` are closed catalogues (Glob/Regex; Sprintf/Clock/Binary/Regsub) a pack cannot extend |
| Callback *callee-shape* declaration | tclvfs's 9-shape `vfshandler` callback | on the registering command, only `-appends {AtLeast N}` / `Unknown` is available. Mitigated, and well: spec the handler proc itself as a `command` with nine `subcommand`s, which is fully expressible |
| Runtime-assembled ensembles | `namespace ensemble create -map` where the map splices same-file procs | a pack declares commands, not the runtime construction of them |
| Runtime-computed argument grammars | SpiceGenTcl's computed `argparse` definitions; mustache's position-dependent lambda arity | irreducibly dynamic — `Unknown` is the honest answer for any spec system, native included |

Method-scoped taint sinks are a registry change rather than a DSL one;
the rest are statements about what a static description of a command can
be.

## Coverage matrix

Every key of both tables in `rust/tcl-spec-studio/src/schema.rs`, in
schema order. "excluded" rows carry the reason.

| `CommandSpec` key | DSL spelling | notes |
|---|---|---|
| `name` | `command NAME { … }` | the statement's own name word; `-override` claims a shipped name |
| `traits` | `traits {TRAIT …}` | trait words verbatim from the traits vocabulary; repeatable, unioned |
| `dialects` | `dialects {SET …}` | dialect members verbatim, plus the `tclX.Y+` and `all-tcl` / `tcl8.x` set words |
| `arity` | `arity N`, `N..M`, `N..`, `..M`, `..` ?-step S? ?-also N? ?-positionals? | the `..` range word is the whole `Arity` struct |
| `arity_windows` | `arity SHAPE ?-positionals? -introduced V ?-deprecated V? ?-retired V?` | since 1.2; the same row with a lifecycle. Repeatable, must not overlap; the ungated `arity` row stays the fallback |
| `arg_roles` | `arg N -role ROLE` |  |
| `arg_role_resolver` | `arg_role_resolver {words ctx} { … }` \| `-native ID` \| `from-manufacturers` | also **derived** from `clause_grammar`; emitter verb `role IDX ROLE` |
| `arg_role_count_resolver` | `arg_role_count_resolver -native ID` | exact evaluated cardinality without reading values; known native descriptor required; Tcl count bodies are rejected until typed count evaluation is supported |
| `arg_role_layout_resolver` | `arg_role_layout_resolver -native ID` | actual structured argv and selected available options; unknown values remain unknown; known native descriptor required; Tcl layout bodies are explicitly rejected |
| `arg_role_resolver_roles` | `arg_role_resolver_roles {ROLE …}` | since 2.1; the required, non-empty complete set the dynamic resolver can emit |
| `arg_presentation` | `arg N -layout BlockScript\|InlineScript` |  |
| `arg_domains` | `arg N -domain {Range LO HI}\|Port\|Any` | since 2.3; `max` / `min` are the integer sentinels, as for an option's `-integer` |
| `repeated_args` | `repeat ROLE -from N -stride N ?-exclude-trailing N? ?-optional-leading? ?-conditional?` | one row per layout |
| `frame_effect` | `frame_effect -level-word W -layout L` | both payloads are closed enums, so fully declarative |
| `clause_shape_check` | **derived** from `clause_grammar`; `-native ID` escape | no hook body needed for any chain the grammar can spell |
| `command_prefixes` | `arg N -appends {Exactly 2}` | implies `-role CommandPrefix` |
| `command_prefix_resolver` | `command_prefix_resolver {words ctx} { … }` \| `-native ID` | emitter verb `prefix IDX {Exactly N}` |
| `script_timing_resolver` | `script_timing_resolver {words ctx} { … }` \| `-native ID` | emitter verb `timing IDX SameInvocation\|Deferred\|ReferenceOnly`; only an already-executable position is eligible |
| `callback_taint_inputs` | `callback_taint_inputs {{INDEX {%A %K}} …}` | finite user-controlled substitutions for deferred positional callbacks; framework metadata is rejected |
| `return_type` | `return_type T` |  |
| `var_write_typing` | `var_write_typing ReturnValue\|Destructured\|{Fixed T}\|{ElementsOf N}` | variant word + positional payload |
| `return_elements` | `return_elements {VARIANT payload …}` | same rule |
| `var_elements_effect` | `var_elements_effect {VARIANT payload …}` | same rule |
| `representation_effect` | `representation_effect {VARIANT payload …}` | same rule |
| `arg_types` | `arg N -type T ?-shimmers? ?-transparent {T …}?` |  |
| `subcommands` | `subcommand NAME { … }` | one block per subcommand |
| `allow_unknown_subcommands` | `allow_unknown_subcommands ?yes\|no?` |  |
| `prefix_matching` | `prefix_matching Enabled\|Strict` |  |
| `default_form_first_word` | `default_form_first_word Integer` |  |
| `hover` | `hover { … }` | block; see the hover statements below |
| `forms` | `form KIND {synopsis} ?-dialects {…}? ?-introduced V? ?-deprecated V? ?-retired V?` | one row per form; the three releases are `FormSpec.lifecycle` |
| `command_forms` | `refine NAME { … }` | one block per invocation form (2.0); the body takes `arity`, `selector {WORD …} ?-exact?`, `arg N -role R`, `option …`, the four `option_*` relations, `available`/`dialects`, `traits`, `mutator`, `side_effect …` / `side_effects none`. An omitted overlay inherits, so `traits {}` and no `traits` row are different declarations. The descriptor's native halves (`completion`, `dispatch_dependencies`, `literal_argument_validator`) stay Rust-only and a form carrying one is reported, not thinned. Plain `forms` still only documents synopsis/lifecycle. |
| `semantic_operation` | `semantic_operation Invoke\|{Intrinsic ID}\|{StructuredLowering ID}` | an operation identity, so it keeps the enum spelling rather than `-native` |
| `semantic_operation_windows` | `semantic_operation SPELLING -introduced V ?-deprecated V? ?-retired V?` | since 2.2; one row per window, beside the plain row. Repeatable, must not overlap, and a window the primary release does not settle selects nothing |
| `completion` | **excluded** | `CompletionDescriptor` describes the command's *control-flow edges*, so a wrong value corrupts the CFG rather than one value — see "Why `completion` is excluded and `const_fold` is not". The traits `BREAKS_LOOP` / `CONTINUES_LOOP` / `CATCHABLE_THROW` stay authorable and cover the standard codes. Where a pack does state one (`completion {CODE …}`), trailing `-partial` / `-complete WINDOW` flags state its `Knowledge` as for `world_effects` |
| `assigns_variable_at` | `assigns_variable_at N` |  |
| `safe_on_uninit` | `safe_on_uninit {SET …}` |  |
| `const_fold` | `const_fold {words ctx} { … }` \| `-native ID` | emitter verb `fold VALUE`; no call = no fold |
| `const_fold_versioned` | `const_fold_versioned {words ctx} { … }` \| `-native ID` | same, with `tcl-version` in `ctx` |
| `lowering_hook` | `lowering_hook -native ID` | closed catalogue |
| `codegen_hook` | `codegen_hook -native ID` | closed catalogue |
| `codegen_hook_windows` | `codegen_hook -native ID -introduced V ?-deprecated V? ?-retired V?` | since 2.2; the plain row with a lifecycle is one window, as `arity`'s is. Repeatable, must not overlap |
| `inline_codegen_hook` | `inline_codegen_hook -native ID` | closed catalogue |
| `inline_codegen_hook_windows` | `inline_codegen_hook -native ID -introduced V ?-deprecated V? ?-retired V?` | the same lifecycle-window contract |
| `bpf_op` | `bpf_op -native ID` | BPF dialect only; unsupported by the loader |
| `analyser_hook` | `analyser_hook -native ID` | closed catalogue |
| `return_type_hook` | `return_type_hook -native ID` | closed catalogue; names the algorithm that types a call whose result shape moves with the call (`lsearch -inline`, `regsub`'s positional count). `return_type` stays the one-value-per-command answer and the hook wins over it |
| `command_table_effect` | `command_table_effect DefinesProcedure\|RenamesCommands\|CreatesAliases` |  |
| `side_effects` | `side_effect TARGET ?-reads? ?-writes? ?-side S? ?-dialects {…}? ?-introduced V? ?-deprecated V? ?-retired V?` and `effects -partial` / `effects -complete {FROM UNTIL}` | one row per effect; the three releases are `SideEffect.lifecycle`. The `Knowledge` wrapper is `Unknown` with no rows, `Partial` with rows or `-partial`, `Complete` with `-complete` |
| `world_effects` | `world_effects none\|NAME\|{ … } ?-partial? ?-complete WINDOW?…` | block carries composition / access / callback / dynamic_fallback; `resolver` is reference-only. **Only `composition` is loaded**; unsupported semantic rows exclude strong analysis with a notice. The `Knowledge` wrapper is `Unknown` with no row, `Partial` with a row, `Complete` with `-complete` |
| `state_transitions` | `state_transitions NAME\|{ … } ?-partial? ?-complete WINDOW?…` | block carries composition / argument_shape / widen / covers / commit, every row loaded; `resolver` takes `none`, `from-frame-effect`, `-native ID`, or a body whose verbs are `alias LOCAL TARGET ?-level LEVEL?` / `namespace-variable NAME` (variable-cell alias facts only); no call = no transitions |
| `dispatch_dependencies` | **excluded** | specialisation-proof machinery whose meaning is defined by the optimiser, not by the command; fields.md itself says "leave unset" |
| `result_stability` | `result_stability Unknown\|ReferentiallyTransparent\|Volatile\|{ReadsVersionedWorld {D …}} ?-partial? ?-complete WINDOW?…` | the `Knowledge` wrapper is `Unknown` with no row, `Partial` with a row, `Complete` with `-complete` |
| `literal_argument_validator` | `literal_argument_validator {words ctx} { … }` \| `-native ID` | emitter verbs `invalid …` / `abstain REASON`; no call = valid |
| `constraints` | `constraints -inputs {invocation} {words ctx} { … }` | the rare escape hatch, consulted only when every declarative option relation reported nothing. Readers `option-present` / `option-value` / `literal N` / `arg-count`; emitters `invalid SLOT MESSAGE ?-conflict?` / `abstain`; no call = no report |
| `inferred_storage_type` | `inferred_storage_type Dict\|List\|Array` |  |
| `required_package` | `required_package NAME` | also settable pack-wide with `default` |
| `excluded_events` | `excluded_events {EVENT …}` |  |
| `unsafe_command` | `unsafe_command ?yes\|no?` |  |
| `closed_value_args` | `arg N -closed` |  |
| `arg_values_accept_prefix` | `arg_values_accept_prefix ?yes\|no?` |  |
| `event_requires` | `event_requires NAME\|{ … }` | block of the eight plain-data fields |
| `event_requirement_forms` | `event_requirement_form {word …} ?-only-in {E …}? ?{ … }?` | trailing block is a nested `event_requires` |
| `data_collection` | `data_collection -native ID` | reference-only: the collect/release descriptor is paired with protocol machinery outside the registry |
| `side_switch_target` | `side_switch_target Client\|Server` |  |
| `event_handler_priority` | `event_handler_priority -default N ?-warn-implicit?` |  |
| `options` | `option NAME ?-flag value? …` | one row per option; see the option flag table. `-effect {disables\|selects AXIS VALUE}\|{suppresses-role ROLE}\|{reserves-trailing-words N}\|ends-options` and `-family NAME` declare the option's option-effect descriptor — see "Options with semantic effects" |
| `option_relations` | `option_conflict {TERM …}` / `option_requires SUBJECT {TERM …}` / `option_requires_one_of SUBJECT {TERM …}` / `option_forbids SUBJECT {TERM …}`, each `?-dialects {…}? ?-message {…}? ?-introduced V? ?-deprecated V? ?-retired V?` | one row per relation; a relation only exists once both its operands do, which is what its own three releases say. A term is `-name`, `{-name value}`, `{arg N}` or `{arg N value}`; an empty subject (`{}`) makes the relation unconditional |
| `option_effect_families` | `option_effect_family NAME { base all-on\|all-off\|{only AXIS VALUE} combine accumulate\|last-wins ?-introduced V? }` | one row per family; the options that cite it by name (`-family NAME`) share where its axis starts and how they combine — see "Options with semantic effects" |
| `option_placement` | `option_placement Leading\|Anywhere` | where the command's options may be found — `Leading` (the default, and what core Tcl's C option loops do) stops at the first non-option word; `Anywhere` keeps recognising them between positionals up to `--` |
| `reserved_trailing_words` | `reserved_trailing_words N` |  |
| `arg_values` | `arg N -values {v …}` \| `arg N -values-from NAME` | `values NAME { … }` declares the shared table, whose rows carry `-min-tcl` (the Tcl axis) and the three releases (the package axis) independently |
| `versioned_arg_values` | `versioned_arg_value N VALUE ?-introduced V? ?-deprecated V? ?-retired V?` | one row per gate; the command-level mirror of the subcommand rows, legal at either scope since 1.1 |
| `body_kind` | `body_kind Plain\|Structural` |  |
| `script_lookup_scope` | `script_lookup_scope InvokingFrame\|GlobalFrame\|TriggerFrame` | independent executable entry frame; no callback reach or future command table grant |
| `body_arg_implicit_args` | `body_arg_implicit_args N` |  |
| `taint_output_sink` | `taint_output_sink CODE` |  |
| `taint_output_sink_subcommands` | `taint_output_sink_subcommands {NAME …}` |  |
| `taint_log_sink` | `taint_log_sink CODE` |  |
| `taint_network_sink_args` | `taint_network_sink_args {N …}` | tri-state: absent = unset, `{}` = declared empty |
| `taint_code_sink_args` | `taint_code_sink_args {N …}` | same tri-state |
| `taint_numeric_coercion` | `taint_numeric_coercion IntegerModeOperands` | the argument words a call reads as numbers (a T100 numeric-coercion sink); absent = none. Command-only |
| `taint_interp_eval_subcommands` | `taint_interp_eval_subcommands {NAME …}` |  |
| `taint_source` | `taint_source {COLOUR …}` |  |
| `taint_transform` | `taint_transform {COLOUR …}` |  |
| `taint_transform_when` | `taint_transform_when MappingDeletesCrlf` | the argument-shape proof a call must pass before `taint_transform` is claimed; absent = always claimed |
| `taint_double_encode_colour` | `taint_double_encode_colour {COLOUR …}` |  |
| `taint_sink_safe_colour` | `taint_sink_safe_colour {COLOUR …}` |  |
| `taint_sink_gate` | `taint_sink_gate {words ctx} { … }` \| `-native ID` | emitter verbs `sink-applies` / `sink-suppressed`; no call = **applies** |
| `credential_options` | `credential_options {-flag …}` |  |
| `sensitive_headers` | `sensitive_headers {NAME …}` |  |
| `setter_constraints` | `setter_constraint N -prefix P -code CODE -message {…}` | one row per constraint |
| `pattern_type` | `pattern_type Glob\|Regex` |  |
| `format_string_type` | `format_string_type Sprintf\|Clock\|Binary\|Regsub` |  |
| `tcllib_package` | `tcllib_package NAME` |  |
| `introduced_version` | `introduced_version V` | `Lifecycle.introduced` |
| `deprecated_version` | `deprecated_version V` | `Lifecycle.deprecated` |
| `retired_version` | `retired_version V` | `Lifecycle.retired` |
| `deprecation_fix` | `deprecation_fix -replace WORD -description {…} -safety S` | `Lifecycle.deprecation_fix`; an option row spells the same data as one block word, `-deprecation-fix {…}`. The contextual-callback variant is reference-only at both levels |
| `warn_missing_import` | `warn_missing_import ?yes\|no?` |  |
| `is_namespace_exported` | `is_namespace_exported ?yes\|no?` |  |
| `xc_translatable` | `xc_translatable yes\|no` | argument required — absent means unset |
| `deprecated_replacement` | `deprecated_replacement NAME` |  |
| `deprecated_replacement_drop_in` | `deprecated_replacement_drop_in ?yes\|no?` |  |
| `alias_of` | `alias_of NAME` | the shipped builtin this pack command is — the target whose own codegen-axis stamps a bundled pack may carry (`docs/design/compiler/registry-consumer-contracts.md` § "The loader's stamp rejection rule"); dropped, with a warning, from a transitive or development dependency's pack |
| `runtime_backing` | `runtime_backing none\|host-native\|shipped-builtin ID\|tcl-body {-package-source PATH ?-evaluate?}\|tcl-body {-pack-text {TEXT} ?-evaluate?}` | how the command's behaviour reaches the runtime (`docs/design/compiler/registry-consumer-contracts.md` § "Four rungs of codegen meeting `.tclspec`", rung 4); every shipped core command declares one, and an unstated one reads as `none`. A `-pack-text` body is reported at load; a backing is dropped, with a warning, from a transitive or development dependency's pack. `-evaluate`, before or after the source, is the author's assertion that the analyser may run the body to fold a call: no declared implementation is derived from a body without it |
| `byte_array_payload` | `byte_array_payload -replace-data-index N ?-message-flag-shift?` |  |
| `byte_array_effect` | `byte_array_effect None\|Transparent\|Coerces\|CaseFolds\|Encodes\|{Rebinarifies N}` |  |
| `definition_body` | `definition_body NAME\|{ … }` | a shipped grammar by name (`tcloo`, `tcloo-configurable`, `snit`, `snit-widget`, `itcl`), a pack `descriptor`, or the inline block — see "Definer grammars and scoped bodies" |
| `manufacturer_methods` | `manufacturer KEYWORD ?-unexported? ?-names-instance-at N? ?-definition-body-at N? -constructor-args-from N` | one row per method |
| `case_list` | `case_list NAME\|{ … }` | `switch` / `expect` by name, or the plain-data fields inline (the match-mode, case-folding and terminator switches are option rows' effects) |
| `oo_context_facts` | `oo_context_fact WORD FACT` | one row per fact |
| `self_receiver_words` | `self_receiver_words {WORD …}` |  |
| `object_class` | `object_class NAME` \| `object_class NAME ?-superclass {…}? ?-allow-unknown? ?-method-prefix-matching Enabled\|Strict? { method … }` | `method` rows reuse the `subcommand` body grammar; method matching defaults to `Strict` |
| `defines_symbol` | `defines_symbol -name-arg N ?-detail-arg N? ?-requires-arg N? -kind KIND` |  |
| `body_scope` | `body_scope NAME\|{ … }` | a shipped environment by name, a pack `descriptor`, or the inline block; **spelled from `ScopedCommandEnv`, not exercised by a port** |
| `binds_handle` | `binds_handle -name-from {Word N} -class-from {Word N} ?-keyword {N WORD}?` |  |
| `creates_instance_at` | `creates_instance_at N` |  |
| `tk_geometry` | `tk_geometry Exclusive\|Independent ?-container-option OPTION? ?-direct-form? ?-placement-subcommand NAME? ?-release-subcommands {NAME …}?` | geometry-manager container, placement-form, and release semantics; since 1.2 |
| `defines_command_at` | `defines_command_at N` |  |
| `context_gate` | `context_gate {words ctx} { … }` \| `-native ID` | emitter verb `reject MESSAGE`; `ctx` carries `in-event-body` |
| `implementation_namespace` | `implementation_namespace NS` |  |

| `SubCommand` key | DSL spelling | notes |
|---|---|---|
| `name` | `subcommand NAME { … }` | the statement's own name word |
| `traits` | `traits {TRAIT …}` | trait words verbatim from the traits vocabulary; repeatable, unioned |
| `arity` | `arity N`, `N..M`, `N..`, `..M`, `..` ?-step S? ?-also N? ?-positionals? | counted after the subcommand word |
| `arity_windows` | `arity SHAPE ?-positionals? -introduced V ?-deprecated V? ?-retired V?` | since 1.2; same contract as at command scope |
| `detail` | `detail {…}` |  |
| `synopsis` | `synopsis {…}` |  |
| `hover` | `hover { … }` | block; see the hover statements below |
| `arg_roles` | `arg N -role ROLE` |  |
| `arg_role_resolver` | `arg_role_resolver {words ctx} { … }` \| `-native ID` \| `from-manufacturers` | also **derived** from `clause_grammar`; emitter verb `role IDX ROLE` |
| `arg_role_count_resolver` | `arg_role_count_resolver -native ID` | exact evaluated cardinality without reading values; known native descriptor required; Tcl count bodies are rejected until typed count evaluation is supported |
| `arg_role_layout_resolver` | `arg_role_layout_resolver -native ID` | actual structured argv and selected available options; unknown values remain unknown; known native descriptor required; Tcl layout bodies are explicitly rejected |
| `arg_role_resolver_roles` | `arg_role_resolver_roles {ROLE …}` | since 2.1; the required, non-empty complete set the dynamic resolver can emit |
| `arg_presentation` | `arg N -layout BlockScript\|InlineScript` |  |
| `arg_domains` | `arg N -domain {Range LO HI}\|Port\|Any` | since 2.3; `max` / `min` are the integer sentinels, as for an option's `-integer` |
| `repeated_args` | `repeat ROLE -from N -stride N ?-exclude-trailing N? ?-optional-leading? ?-conditional?` | one row per layout |
| `command_prefixes` | `arg N -appends {Exactly 2}` | implies `-role CommandPrefix` |
| `command_prefix_resolver` | `command_prefix_resolver {words ctx} { … }` \| `-native ID` | emitter verb `prefix IDX {Exactly N}` |
| `script_timing_resolver` | `script_timing_resolver {words ctx} { … }` \| `-native ID` | emitter verb `timing IDX SameInvocation\|Deferred\|ReferenceOnly`; indices are after the subcommand word |
| `callback_taint_inputs` | `callback_taint_inputs {{INDEX {%A %K}} …}` | finite user-controlled substitutions for deferred positional callbacks; indices are after the subcommand word |
| `return_type` | `return_type T` |  |
| `var_write_typing` | `var_write_typing ReturnValue\|Destructured\|{Fixed T}\|{ElementsOf N}` | variant word + positional payload |
| `return_elements` | `return_elements {VARIANT payload …}` | same rule |
| `var_elements_effect` | `var_elements_effect {VARIANT payload …}` | same rule |
| `representation_effect` | `representation_effect {VARIANT payload …}` | same rule |
| `arg_types` | `arg N -type T ?-shimmers? ?-transparent {T …}?` |  |
| `pure` | retired | purity is derived from complete facts domains; a `pure` row is dropped with a notice |
| `mutator` | `mutator ?yes\|no?` |  |
| `const_fold` | `const_fold {words ctx} { … }` \| `-native ID` | emitter verb `fold VALUE`; no call = no fold |
| `const_fold_versioned` | `const_fold_versioned {words ctx} { … }` \| `-native ID` | same, with `tcl-version` in `ctx` |
| `lowering_hook` | `lowering_hook -native ID` | closed catalogue |
| `codegen_hook` | `codegen_hook -native ID` | closed catalogue |
| `codegen_hook_windows` | `codegen_hook -native ID -introduced V ?-deprecated V? ?-retired V?` | since 2.2; the plain row with a lifecycle is one window, as `arity`'s is. Repeatable, must not overlap |
| `inline_codegen_hook` | `inline_codegen_hook -native ID` | closed catalogue |
| `inline_codegen_hook_windows` | `inline_codegen_hook -native ID -introduced V ?-deprecated V? ?-retired V?` | since 2.2; the same contract |
| `analyser_hook` | `analyser_hook -native ID` | closed catalogue |
| `return_type_hook` | `return_type_hook -native ID` | closed catalogue; names the algorithm that types a call whose result shape moves with the call (`lsearch -inline`, `regsub`'s positional count). `return_type` stays the one-value-per-command answer and the hook wins over it |
| `command_table_effect` | `command_table_effect DefinesProcedure\|RenamesCommands\|CreatesAliases` |  |
| `options` | `option NAME ?-flag value? …` | one row per option; see the option flag table. `-effect {disables\|selects AXIS VALUE}\|{suppresses-role ROLE}\|{reserves-trailing-words N}\|ends-options` and `-family NAME` declare the option's option-effect descriptor — see "Options with semantic effects" |
| `option_relations` | `option_conflict {TERM …}` / `option_requires SUBJECT {TERM …}` / `option_requires_one_of SUBJECT {TERM …}` / `option_forbids SUBJECT {TERM …}`, each `?-dialects {…}? ?-message {…}? ?-introduced V? ?-deprecated V? ?-retired V?` | one row per relation; a relation only exists once both its operands do, which is what its own three releases say. A term is `-name`, `{-name value}`, `{arg N}` or `{arg N value}`; an empty subject (`{}`) makes the relation unconditional |
| `option_effect_families` | `option_effect_family NAME { base all-on\|all-off\|{only AXIS VALUE} combine accumulate\|last-wins ?-introduced V? }` | one row per family; the options that cite it by name (`-family NAME`) share where its axis starts and how they combine — see "Options with semantic effects" |
| `option_placement` | `option_placement Leading\|Anywhere` | where the command's options may be found — `Leading` (the default, and what core Tcl's C option loops do) stops at the first non-option word; `Anywhere` keeps recognising them between positionals up to `--` |
| `min_abbrev` | `min_abbrev N` |  |
| `prefix_matching` | `prefix_matching Enabled\|Strict` |  |
| `arg_values` | `arg N -values {v …}` \| `arg N -values-from NAME` | `values NAME { … }` declares the shared table, whose rows carry `-min-tcl` (the Tcl axis) and the three releases (the package axis) independently |
| `versioned_arg_values` | `versioned_arg_value N VALUE ?-introduced V? ?-deprecated V? ?-retired V?` | one row per gate; the same statement is legal in a `command` body since 1.1 |
| `subcommand_forms` | `refine NAME { … }` | the subcommand-level twin of `command_forms`, one grammar and one reader |
| `semantic_operation` | `semantic_operation Invoke\|{Intrinsic ID}\|{StructuredLowering ID}` | an operation identity, so it keeps the enum spelling rather than `-native` |
| `semantic_operation_windows` | `semantic_operation SPELLING -introduced V ?-deprecated V? ?-retired V?` | since 2.2; one row per window, beside the plain row. Repeatable, must not overlap, and a window the primary release does not settle selects nothing |
| `completion` | **excluded** | `CompletionDescriptor` describes the command's *control-flow edges*, so a wrong value corrupts the CFG rather than one value — see "Why `completion` is excluded and `const_fold` is not". The traits `BREAKS_LOOP` / `CONTINUES_LOOP` / `CATCHABLE_THROW` stay authorable and cover the standard codes. Where a pack does state one (`completion {CODE …}`), trailing `-partial` / `-complete WINDOW` flags state its `Knowledge` as for `world_effects` |
| `dialects` | `dialects {SET …}` | absent inherits the parent command's set |
| `introduced_version` | `introduced_version V` | `Lifecycle.introduced` |
| `deprecated_version` | `deprecated_version V` | `Lifecycle.deprecated` |
| `retired_version` | `retired_version V` | `Lifecycle.retired` |
| `deprecation_fix` | `deprecation_fix -replace WORD -description {…} -safety S` | `Lifecycle.deprecation_fix`; an option row spells the same data as one block word, `-deprecation-fix {…}`. The contextual-callback variant is reference-only at both levels |
| `safe_on_uninit` | `safe_on_uninit {SET …}` |  |
| `loop_list_header` | `loop_list_header ?yes\|no?` |  |
| `creates_scope_alias` | `creates_scope_alias ?yes\|no?` |  |
| `inferred_storage_type` | `inferred_storage_type Dict\|List\|Array` |  |
| `body_kind` | `body_kind Plain\|Structural` |  |
| `script_lookup_scope` | `script_lookup_scope InvokingFrame\|GlobalFrame\|TriggerFrame` | independent executable entry frame; no callback reach or future command table grant |
| `byte_array_effect` | `byte_array_effect None\|Transparent\|Coerces\|CaseFolds\|Encodes\|{Rebinarifies N}` |  |
| `closed_value_args` | `arg N -closed` |  |
| `arg_values_accept_prefix` | `arg_values_accept_prefix ?yes\|no?` |  |
| `body_arg_implicit_args` | `body_arg_implicit_args N` |  |
| `taint_transform` | `taint_transform {COLOUR …}` |  |
| `taint_transform_when` | `taint_transform_when MappingDeletesCrlf` | the argument-shape proof a call must pass before `taint_transform` is claimed; absent = always claimed |
| `taint_double_encode_colour` | `taint_double_encode_colour {COLOUR …}` |  |
| `taint_output_sink` | `taint_output_sink CODE` |  |
| `credential_arg` | `credential_arg N` | **verbatim coordinates**: the W310 consumer counts the subcommand word itself as index 0, unlike every other per-index subcommand field — see the `HTTP::header` fidelity note |
| `sensitive_headers` | `sensitive_headers {NAME …}` |  |
| `pattern_type` | `pattern_type Glob\|Regex` |  |
| `format_string_type` | `format_string_type Sprintf\|Clock\|Binary\|Regsub` |  |
| `side_effects` | `side_effect TARGET ?-reads? ?-writes? ?-side S? ?-dialects {…}?` | one row per effect |
| `world_effects` | `world_effects none\|NAME\|{ … } ?-partial? ?-complete WINDOW?…` | block carries composition / access / callback / dynamic_fallback; `resolver` is reference-only. **Only `composition` is loaded**; unsupported semantic rows exclude strong analysis with a notice. The `Knowledge` wrapper is `Unknown` with no row, `Partial` with a row, `Complete` with `-complete` |
| `state_transitions` | `state_transitions NAME\|{ … } ?-partial? ?-complete WINDOW?…` | block carries composition / argument_shape / widen / covers / commit, every row loaded; `resolver` takes `none`, `from-frame-effect`, `-native ID`, or a body whose verbs are `alias LOCAL TARGET ?-level LEVEL?` / `namespace-variable NAME` (variable-cell alias facts only); no call = no transitions |
| `dispatch_dependencies` | **excluded** | specialisation-proof machinery whose meaning is defined by the optimiser, not by the command; fields.md itself says "leave unset" |
| `result_stability` | `result_stability Unknown\|ReferentiallyTransparent\|Volatile\|{ReadsVersionedWorld {D …}} ?-partial? ?-complete WINDOW?…` | the `Knowledge` wrapper is `Unknown` with no row, `Partial` with a row, `Complete` with `-complete` |
| `literal_argument_validator` | `literal_argument_validator {words ctx} { … }` \| `-native ID` | emitter verbs `invalid …` / `abstain REASON`; no call = valid |
| `constraints` | `constraints -inputs {invocation} {words ctx} { … }` | the rare escape hatch, consulted only when every declarative option relation reported nothing. Readers `option-present` / `option-value` / `literal N` / `arg-count`; emitters `invalid SLOT MESSAGE ?-conflict?` / `abstain`; no call = no report |
| `destructive` | `destructive ?yes\|no?` |  |
| `returns_path` | `returns_path ?yes\|no?` |  |
| `is_unescape` | `is_unescape ?yes\|no?` |  |
| `cfg_rewrite_name` | `cfg_rewrite_name NAME` |  |
| `sub_subcommands` | `sub_subcommand NAME ?-detail {…}? ?-synopsis {…}? ?-option_prefix_words N? ?-dialects {…}? ?-introduced V? ?-deprecated V? ?-retired V? ?{ option … }?` | one row per second-level word; the three releases are `SubSubCommand.lifecycle`. The optional trailing block holds `option` rows and is `SubSubCommand.options` — write it only where the operation's option table genuinely differs from its siblings' (`namespace ensemble create` has `-command`, `configure` has `-namespace`), because a consumer that can read the dispatch word takes this table *instead of* the subcommand's, not merged with it. `-option_prefix_words N` counts required positional words after this nested selector before its own options (`configure` consumes one command name). Omitting the block leaves the field unset and inherits; an **empty** block `{}` declares that the operation takes no options at all (`namespace ensemble exists`) |
| `defines_command_at` | `defines_command_at N` |  |
| `max_leading_option_words` | `max_leading_option_words N` |  |


`successful_handler -native Leaf|VariableOperands|CatchOutputs|PossibleBodies` is a recognised
engine-contract spelling in command and subcommand blocks. It is deliberately
excluded from pack-authored strong analysis: a catalogue pack cannot certify
converged runtime implementation identity, physical storage, or observer
boundaries. The loader reports a semantic exclusion rather than dropping the
field and using weaker guessed effects. The Studio preserves the Rust enum for
Rust export and records this exclusion in `render_spectcl::GAPS`.
