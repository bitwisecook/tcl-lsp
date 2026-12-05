# Taint as SpecTcl 3 content: colours, origins, sinks and sanitisers

**Status:** designed 26 November 2026; revised 1 December 2026 for [issue 2555](https://github.com/bitwisecook/tcl-lsp/issues/2555) (*Value shape, advisory twins and trust*, steps 393k–393n) and after a probe of the analyser and a design review (*Code sinks, callbacks and command heads* and *Review of 1 December 2026: unsound rules*, steps 393o–393w); D36 decided 2 December 2026 (no built-in HTML encoder on BIG-IP). Design 393; its steps are plan items 465–479 and 535–547 (spec chapter 12).
See Plan numbers.

**Plan numbers** (26 November 2026): 393a → 465, 393b → 466, 393c → 467, 393d → 468, 393e → 469, 393f → 470, 393g → 471, 393h → 472, 393i → 473, 393j → 474, 393x1 → 475, 393x2 → 476, 393x3 → 477, 393x4 → 478, 393x5 → 479. The [consolidated SpecTcl 3 specification](../spectcl-3/README.md) supersedes this design in detail, and its [crosswalk](../spectcl-3/12-plan-crosswalk.md) maps every proposed number.

**Builds on:**
- [SpecTcl 3](305-spectcl-3.md), for the grammar, the `check` form and facets;
- [consumer hooks](313-consumer-hooks.md), for the gate's abstention rule;
- [Rust and SpecTcl parity](332-rust-spectcl-parity.md), for the field map and the round-trip gate;
- [SpecTcl codegen, VM and runtime](334-spectcl-codegen-vm-runtime.md);
- [F5 integration](360-spectcl-f5-integration.md), for connection-field origins;
- [package surfaces](390-package-surfaces.md) area D, [typed handles](391-handle-types.md) and [typed error codes](392-error-codes.md).

The analyser's current internals are described in
[taint-analysis.md](../../compiler/taint-analysis.md). This doc designs the
model that the registry, SpecTcl 3, the analyser, the VM and the runtime share.

## Problem

Taint is the richest security model in the registry, and SpecTcl spells it
field by field. 332 maps the 15 taint fields to "the same words"
(`332-rust-spectcl-parity.md:236`). That keeps parity, but it carries six
structural limits into 3.0:

1. **The colour set is closed and copied six times.**
   - `TaintColour` is a 17-bit `bitflags` (`tcl-registry/src/taint.rs:50`) whose atoms are `TaintColourAtom` (`taint.rs:96`, `ALL` at `:135`).
   - The compiler keeps its own bitflags (`tcl-compiler/src/taint.rs:137`), bridged atom by atom (`taint/registry_colours.rs:198`, asserted equal at `:220`).
   - `TaintBasis` repeats the 17 by hand for summaries (`taint_interproc.rs:87`, `ALL` at `:110`).
   - Hover labels 13 of them (`tcl-lsp-core/src/hover/variables.rs:518`).
   - The SpecTcl catalogue has its own name table (`tcl-spectcl/src/catalogue.rs:885`), and the loader drops any other name (`loader/value_parsers.rs:222`).

   `TaintColourAtom`'s doc comment (`taint.rs:89-94`) promises that a new atom breaks every exhaustive match. Only `compiler_colour_atom` is one; the other four copies would silently miss it. A library can't add `sql.bound` at all.
2. **Sinks are diagnostic codes, not kinds.**
   - `taint_output_sink` holds `"T101"`, `"IRULE3001"`, `"IRULE3002"` or `"IRULE3004"` (`puts_.rs:164`, `http__respond.rs:120`, `http__cookie.rs:342`, `http__redirect.rs:37`), and `taint_log_sink` holds `"IRULE3003"` (`irules/log.rs:44`).
   - Which colour makes a value safe at which sink lives in the consumer: `sink_colour_mitigated` matches on `DiagCode` (`taint/sink_warnings/sink_emission.rs:44-56`) over masks `T102_SAFE`, `CRLF_SAFE` and `REDIRECT_SAFE` (`tcl-compiler/src/taint.rs:201`, `:221`, `:229`).
   - `Traits::TAINT_SINK` (`traits.rs:557`) marks code sinks (`exec_.rs:53`), path sinks (`cd.rs:71`, `load.rs:94`) and `puts` (`puts_.rs:113`) with one bit.
3. **Origin and mitigation share one set.** `TAINTED` is a "may" bit and every other colour is a "must" bit, so the join special-cases it (`tcl-compiler/src/taint.rs:324-346`). There is no way to say where a value came from, so a secret and an attacker's string are the same thing.
4. **Sources are partly hardcoded.** `IRULES_TAINT_SOURCE_PREFIXES` (`taint.rs:351`), `TAINTED_REFS` (`tcl-mcp/src/irule_test.rs:53`), and `is_taint_source` ignores its dialect (`taint.rs:381`).
5. **Validators don't exist.** `if {[string is integer -strict $x]} { exec sleep $x }` still warns (repro in *Bugs*). The only refinement is `is_sanitiser`, which launders any call whose return type is `Int` or `Boolean` (`taint.rs:548-556`).
6. **Secrets are literal-only.** `credential_options` (one use, `http__geturl.rs:257`), `DEFAULT_CREDENTIAL_OPTION_NAMES` (`spec.rs:257`) and `sensitive_headers` (`http__cookie.rs:138`, `:312`) drive W310, which fires only on a literal (`kcs-diagnostic-w310-hardcoded-credential.md`). A token read from `env` and printed draws T101 "injected content", not "secret disclosed".

The 2.x spelling is the field name with upper-case colours:
`taint_source {TAINTED}` (`docs/design/spec-dsl-examples/irules-http-header.tclspec:17`),
read by `loader/command/body_statements.rs:492-553`. `taint_sink_gate` is a hook
row (`body_statements.rs:766`, `HookFamily::TaintSinkGate` at `pack_hooks.rs:109`,
abstention "the sink applies" at `:196`). `security_floor.rs:118` keeps an
override from weakening any shipped taint fact; this design keeps that floor.

## The model

A value's taint fact is a pair:

- **origins**, a "may" set: where the value may have come from (`client`, `channel`, `env`, `argv`, `secret`, a pack's own). An empty set is clean.
- **colours**, a "must" set: properties proved of every tainted contributor (`crlf-free`, `shell-atom`, `sql.bound`).

At a control-flow join, origins union and colours intersect over the tainted
inputs only, which is today's rule (`tcl-compiler/src/taint.rs:315-346`) with `TAINTED` replaced
by "origins non-empty". A sink fires when the value has an origin the sink
cares about and lacks every colour the sink accepts.

### Colours: a closed core plus an open table

```spectcl
colour crlf-free        { core ; concat all   ; hover { summary {No CR or LF octet.} } }
colour non-empty        { core ; concat any   ; hover { summary {At least one character.} } }
colour path-prefixed    { core ; concat lead  ; implies {non-empty non-dash-prefixed non-pipe-prefixed} }
colour non-pipe-prefixed { core ; concat lead ; hover { summary {Does not begin with |; may be empty.} } }
colour path-normalised  { core ; concat none  ; implies non-pipe-prefixed }   ;# not non-empty: file normalize "" is 
colour ip-address       { core ; concat none  ; implies {non-dash-prefixed crlf-free shell-atom} }   ;# admits a %ID route-domain suffix (21.1)
colour shell-atom       { core ; concat none }
colour sql.bound        { concat none ; hover { summary {Reaches SQL only as a bound parameter.} } }
colour xpath.escaped    { concat all }
colour redis.key-safe   { concat all ; implies crlf-free }
colour irules.header-safe { concat all ; implies crlf-free ; available iRules 11.0- }
```

- **`implies`** edges replace `augment_source_colours` (`taint.rs:509-518`). The loader takes the closure, and a cycle is a load error.
- **`concat`** says what concatenation does to the colour: `all` (kept when every tainted part has it), `lead` (kept when every part up to and including the first `non-empty` one has it, or every part has it, so `/$x` stays path-prefixed; it replaced `first`, which is unsound for a colour the empty string has: *Value shape, advisory twins and trust*), `any` (kept when any part has it; `non-empty` only) or `none` (dropped). `strcat`, `append`, `string cat`, `subst` and the VM's opcodes read it, so one row serves the analyser and the run-time mode. `format`, the `concat` command and `string map` are not plain concatenation and have their own rules (*Review of 1 December 2026: unsound rules*, *Formatting is not concatenation*).
- **Meet and join.** Colour sets form a powerset lattice under the implication closure. The join at a merge is closed intersection. The meet, used when a validator adds a fact to an already coloured value, is closed union.
- **Names.** Core colours are bare (`crlf-free`). Pack colours carry a dotted library prefix (`sql.bound`), checked against the declaring library's name, so two packs can't collide.
- **`core`** is legal only in the trusted tier, like `dialect` rows (`305-spectcl-3.md:126`).

`channel` is not a colour. It is "has a handle type under `channel`" (391), and
it leaves the colour table when 391c lands (`391-handle-types.md:315`).

```mermaid
flowchart BT
  clean["clean: no origin"]
  t["tainted: origins non-empty, no colour proved"]
  nd["non-dash-prefixed"]
  pp["path-prefixed"]
  cf["crlf-free"]
  sa["shell-atom"]
  ip["ip-address, port, fqdn"]
  hs["irules.header-safe (pack)"]
  sb["sql.bound (pack)"]
  t --> nd
  t --> cf
  t --> sa
  t --> sb
  nd --> pp
  nd --> ip
  cf --> ip
  sa --> ip
  cf --> hs
  t -. "join drops to" .-> clean
```

An arrow points from a weaker fact to a stronger one: `ip-address` implies the
three colours below it. A join moves down; a sanitiser or validator moves up.

### Origins

```spectcl
origin client  { hover { summary {Sent by the network peer.} } }
origin channel { hover { summary {Read from a channel.} } }
origin env     { }
origin argv    { }
origin user    { hover { summary {Typed into Tk by the local user: entry callbacks, dialogs.} } }   ;# not stdin (1 December review)
origin secret  { discloses }          ;# sinks marked -discloses fire on it
```

Where origins attach:

| Place | Spelling | Replaces |
|---|---|---|
| command result | `result -origin channel` | `taint_source`, `Traits::TAINT_SOURCE` |
| result of the zero-argument form | `form get { result -origin client }` (no `-colour path-prefixed`: *The appliance answers for iRules getters*) | `TAINT_SOURCE_ZERO_ARGS`, the `only_flags` rule (`taint.rs:436-445`) |
| a variable a command writes | `arg varName -writes -origin channel` | `TAINTS_VAR_WRITES` |
| a callback substitution | `option -validatecommand -callback-origin {%P user}` | `callback_taint_inputs` (`spec.rs:483`) |
| special variable | `variable env -kind Array -access ReadWrite -provider Environment -origin env` (and `argv` the same with `-kind Scalar -provider Interpreter -origin argv`) | `read_taint` (`special_vars.rs:348`) |
| iRules connection field | `field http.request.uri … -origin client` (360) | `IRULES_TAINT_SOURCE_PREFIXES`, `TAINTED_REFS` |
| channel read | `arg channelId -handle channel -reads` (391) | `gets`, `read` and `chan gets` source rows |
| secret | `option -password -secret`, `header-class sensitive {authorization …}` | `credential_options`, `sensitive_headers`, `SENSITIVE_HTTP_HEADERS` (`taint.rs:593`) |

A channel read's origin comes from the handle: a `file` opened from a literal
path is `channel`, a `socket` is `client`, and `stdin` is `channel`: under
inetd it is the socket and under CGI the request body (*Origins: `stdin` and
`env` are not local input*).
That ties origins to 391's lattice instead of a per-command list.

### Sink kinds

```spectcl
sink code     { -origins any     -safe list-canonical -code T100 -severity warning }   ;# and a head safe at the command sink (393o)
sink command  { -origins any     -safe enumerated     -code T100 -severity warning -advisory W307 }
sink command-prefix { -origins any -safe list-canonical -code T100 -severity warning }   ;# head checked at the command sink
sink pipeline { -origins any     -safe non-pipe-prefixed -code T100 -severity warning -advisory W103 }
sink shell    { -origins any     -safe shell-atom     -code T100 -severity warning }
sink path     { -origins any     -safe path-bounded   -code W313 -severity warning }   ;# path-normalised is not containment (393k)
sink option   { -origins any     -safe non-dash-prefixed -code T102 -severity warning }
sink network  { -origins any     -safe {ip-address fqdn} -code T104 -severity warning }
sink interp   { -origins any     -safe list-canonical -code T105 -severity warning }
sink regex    { -origins any     -safe regex-literal  -code T103 -severity info }
sink numeric  { -origins any     -safe {}             -code T100 -severity warning }
sink output   { -origins any     -safe crlf-free      -code T101 -severity warning -discloses }
sink log      { -origins any     -safe crlf-free      -code {T101 f5-tcl IRULE3003} -discloses }
sink header   { -origins any     -safe crlf-free      -code IRULE3002 -discloses }
sink html     { -origins any     -safe html-escaped   -code IRULE3001 -discloses }
sink redirect { -origins any     -safe origin-relative -code IRULE3004 }   ;# not path-prefixed: //host is another origin (21.1)
sink sql      { -origins any     -safe sql.bound      -code T107 -severity warning }   ;# library sqlite3
```

- **`-safe`** lists colours, any one of which makes the value safe. It replaces the three masks and the `DiagCode` match. A pack can widen a core sink's `-safe` only by a colour that implies one already there, which keeps `security_floor` meaningful.
- **`-discloses`** makes the sink fire on the `secret` origin with T108 ("secret reaches output"), whatever the colours.
- **Severity and code** are per sink and per dialect (`-code {T101 f5-tcl IRULE3003}` picks by dialect family; the first code is the default), so the four iRules codes stop being strings on commands.

A command names the kind on the word that reaches it:

```spectcl
command exec   { arg * -sink shell }                            ;# positional: argv0 and post-pipe words -sink command, redirection targets -sink path (393v)
command eval   { arg * -sink code }
command apply  { arg func -sink code }                         ;# taint_code_sink_args {0}
command open   { arg fileName -sink pipeline -sink path }       ;# not -sink code: list-canonical does not stop a pipeline (393m)
command source { arg fileName -sink code -advisory W300 }
command socket { arg host -sink network ; arg port -sink network }
command puts   { arg string -sink output }
command {HTTP::header} { subcommand insert { arg name -sink header -safe+ irules.header-safe ; arg value -sink header } }
command {interp eval} { arg * -sink interp }
command {switch} { versions {core tcl 9.1-} { arg string -sink numeric -when {present -integer} } }
handle sqlite3-db { kind command ; subcommand eval { arg sql -embedded sql -dialect sqlite -sink sql } }   ;# 390 area D
```

### Sanitisers, transforms and validators

```spectcl
command {uri::encode} { result -adds url-encoded ; arg 0 -double-encodes url-encoded }
command {file join}   { result -adds path-joined }
command {string map}  { result -adds crlf-free -when {native MappingDeletesCrlf}
                        result -adds html-escaped -when {native MappingEscapesHtml} }   ;# 393s: the only HTML encoder on BIG-IP
command regsub        { result -adds regex-literal -when {native RegsubQuotesRegexMetacharacters} }
command {string is}   { refines {arg end} -adds {shell-atom non-dash-prefixed crlf-free} \
                            -when {all {present -strict} {value {arg 0} in {digit alnum}}} \
                            -switches {-strict -failindex} -on true }
command regexp        { arg exp ; arg string
                        refines {arg string} -adds-from-pattern {arg exp} -switches {-nocase --} -on true }
command {string length} { result -clean }                       ;# replaces is_sanitiser's Int rule
```

- **`-adds`** is `taint_transform`; `-when {native ID}` is `taint_transform_when`. `native` is a new `check` atom that names a member of a closed Rust catalogue (`TaintTransformCondition::ALL`, `taint.rs:825`), so the two conditions keep their proofs and need no Tcl body.
- **`refines … -on true|false`** is new: a validator adds colours to the named word's variable (a plain, unlinked, untraced scalar only: *Review of 1 December 2026: unsound rules*) on the branch where the call returned true (or false). The analyser applies it at the `Terminator::Branch` that reads the call (`sink_warnings/branch_conditions.rs:45`), so `if {![regexp {^[a-z]+$} $x]} { error bad }` colours `$x` on the fall-through. A validator is sound in three ways, each checked by worked example 7:
  - **per class.** `string is integer -strict` is true for `-5`, ` 5`, `"5\n"` and `"\n5\n"` (and `1_000` on 9.1), so `integer` adds no colour. `digit` and `alnum` with `-strict` accept only letters or digits, so they add the three colours; without `-strict` the empty string passes, so the `-when` requires `-strict`.
  - **per switch.** `-switches LIST` lists the switches with which the refinement holds; at a call with any other switch the refinement does not apply. `regexp -line {^[a-z]+$} "abc\nrm -rf"` returns 1 (and `-lineanchor` on Tcl), so `regexp` allows only `-nocase` and `--`. A row with no `-switches` applies only to calls with no switch.
  - **per condition shape.** `Terminator::Branch` carries the whole condition. The refinement applies only when the condition is the call or `![call]`, or decomposes: the true arm of `A && B` refines by both A's and B's true results, and the false arm of `A || B` by both false results. Any other shape refines nothing, so `if {[string is digit -strict $x] || $force} {exec sleep $x}` keeps its T100, as Tcl runs that arm with `x="1; touch …"`.
- **`-adds-from-pattern`** reads a literal pattern anchored with `^` and `$` and maps its class to colours: `^[a-z]+$` gives `shell-atom crlf-free non-dash-prefixed`, `^[0-9]+$` the same, and an unanchored pattern gives nothing. Without `-line` or `-lineanchor`, `$` matches only at the end of the string (`regexp {^[a-z]+$} "abc\nrm -rf"` is 0). The map is one table in the registry.
- **`result -clean`** names fixed-width results. `is_sanitiser` stays only as the default for a row with no taint facts and a numeric `returns`.
- **Numeric coercion** is the `numeric` sink, so `taint_numeric_coercion` becomes `arg … -sink numeric -when {present -integer}`.

```mermaid
flowchart LR
  src["x from gets stdin, origins channel"] --> test{"string is digit -strict x"}
  test -- "true" --> refined["x with shell-atom, crlf-free, non-dash-prefixed"]
  test -- "false" --> raw["x with no colour"]
  refined --> sink1["exec sleep x: shell sink, safe"]
  raw --> err["error: never reaches the sink"]
  refined --> j(("join"))
  raw --> j
  j --> after["after the if: colours intersect to none"]
```

### Propagation

The default stays today's: a command with no taint row passes the union of
its arguments' origins and keeps no colour (`shape_unproven`,
`tcl-compiler/src/taint.rs:380`). Rows refine it:

| Construct | Rule | Spelling |
|---|---|---|
| `set`, `return`, `upvar` targets | identity; a callee's writes through `upvar`, `global`, `uplevel` or `namespace upvar` reach the caller as summary frame effects (integration C24), and an unknown callee may write any variable it can reach | built in |
| `strcat`, `append`, `string cat`, `format` | per-colour `concat` | built in, reads `concat` |
| `list`, `lappend`, `dict create` | element facts kept; the whole gains `list-canonical` | `result -elements-from {arg *} -adds list-canonical` |
| `lindex`, `dict get`, `lassign` | the element's facts, or the container's origins and no colours when the key or the element facts are unknown (*Review of 1 December 2026: unsound rules*) | `result -element-of {arg 0}` |
| `foreach` and `lmap` variables, any stride and any number of lists | each variable gets the join (origins union, colours intersect) over every element of the lists it iterates, or the container's origins and no colours when element facts are unknown; `lmap`'s result is a list of the body's results and gains `list-canonical` | built in |
| `dict for {k v}` | `k` gets the join over the dict's keys and `v` over its values, or the container's origins and no colours | built in |
| arrays | per literal key, else the array's join (391's bounded rule); a write with a non-literal key joins into every literal-key slot | built in |
| `subst` of a literal template | origins of every variable and command it reads; colours by `concat`, then drop `crlf-free` if backslashes are on | `result -from {arg end} -unescapes` |
| `subst` of a non-literal template | origins of the template and of every variable in the frame; **no colour**, whatever the switches: the template can name any variable, whose value can hold a newline (worked example 7) | built in |
| handle reads | origin from the handle type (391) | `arg channelId -reads` |
| error messages | `catch`'s message variable gets the origins of the words the raising command saw | `errors -message-from {arg *}` (392) |

The last row matters: `catch {open $userPath} m` puts `$userPath` into `m`, and
`puts $m` is an output sink.

### Interprocedural summaries

`ProcTaintSummary` (`taint_interproc.rs:185`) runs the body once per parameter
per `TaintBasis`, 17 runs each. With an open set that does not scale. The
summary becomes a gen/kill transfer per parameter, and per parameter and sink:

```rust
// design sketch: proposed in this doc; keyed by identity (D-D), never display text
ProcTaintSummary {
    body: BodyUnitRef(/* the proc's body */ b1),
    returns: TaintTransfer { base: TaintFact::CLEAN,
        from_params: &[ParamTransfer { param: 0, passes_origins: true,
                                       keeps: ColourSet::ALL, adds: ColourSet::of(&["crlf-free"]) }] },
    param_sinks: &[ParamSink { param: 0, sink: SinkKindId::SHELL,       // the transfer from entry to the sink
                               keeps: ColourSet::ALL, adds: ColourSet::EMPTY }],
    validates: &[(0, OnResult::True, ColourSet::of(&["shell-atom"]))],   // a predicate proc
}
```

`keeps` and `adds` come from **one walk**. The walk carries, for each
parameter, a transfer `x ↦ (x ∩ K) ∪ G` in place of a fact, with `K` and `G`
closed under `implies` (so the result of a closed `x` stays closed). Transfers
compose, and the join of two transfers is a transfer:
`(x∩K1 ∪ G1) ∩ (x∩K2 ∪ G2) = x∩((K1∩K2) ∪ (K1∩G2) ∪ (G1∩K2)) ∪ (G1∩G2)`.
So a body visit is one walk, as the integration design's one-walk rule
requires, and the summary is the transfer at the return and at each sink.
`param_sinks` keeps the transfer to the sink, not only its kind, so a caller
applies it to the argument's own colours and checks the sink's `-safe`: a
caller passing a `shell-atom` value into `p` draws no T100. The same shape is
a pack row, so a library proc the analyser can't read is declared:
`command mylib::clean { result -from {arg 0} -adds crlf-free }`.

```mermaid
flowchart LR
  callee["proc oneline s: return string map CRLF s"] --> walk["one walk: s carries the transfer x to x"]
  walk --> keeps["keeps: every colour"]
  walk --> adds["adds: crlf-free"]
  keeps --> summary["ParamTransfer for s"]
  adds --> summary
  summary --> caller["caller: puts oneline x"]
  caller --> check{"output sink: crlf-free present?"}
  check -- "yes" --> quiet["no T101"]
```

### Gates

`taint_sink_gate` has one use, `subst_evaluates_commands` (`subst_.rs:272`,
wired at `:347`). It becomes a `-when` predicate on the sink row:

```spectcl
command subst {
    arg string -sink code -when {not {all {present -nocommands} {present -novariables}}}
    versions {core tcl 9.1-} {   ;# replaces the base row (corrected 1 December 2026)
        arg string -sink code -when {not {any {all {present -nocommands} {present -novariables}}
                                              {all {present -backslashes} {not {present -commands}}
                                                   {not {present -variables}}}}}
    }
}
```

313's rule holds: a sink `-when` suppresses the sink only when the predicate is
proved false, so an unknown or an abstaining predicate leaves the sink in
force. This is the reverse of every other `check`, and the image marks the rule
`SinkWhen` so the evaluator can't get it backwards. `-native ID` stays
available for a gate the predicate language can't say; none is known.

The predicate also fixes a bug: the old gate treats `-nocommands` alone as
safe, but `$a([cmd])` inside the template runs `cmd` whenever variables are
substituted. Worked example 3 shows it.

### Versioned facets

| Fact | Tcl 8.4–9.0 | Tcl 9.1 | Jim 0.84 | f5-tcl (iRules) |
|---|---|---|---|---|
| `subst` switches | `-no*` only | adds `-backslashes`, `-commands`, `-variables` | `-no*` only | `-no*` only |
| `subst -nocommands` with `$a([cmd])` | runs `cmd` | runs `cmd` | runs `cmd` | not run (design sketch) |
| `exec` argv redirection (`>f`, `<f`, `2>@1`) | yes | yes | yes | no `exec` |
| `switch -integer` numeric sink | absent | present | absent | absent |
| `interp eval` sink | yes | yes | no `interp` | no `interp` |
| header, html, redirect, log sinks | — | — | — | `HTTP::header`, `HTTP::respond`, `HTTP::redirect`, `log`, `HSL::send` |

The 9.1 and Jim rows are real runs in examples 1 and 3. Each row is a `versions`
block; nothing is a dialect test in the analyser.

## The Rust side

```rust
// design sketch: proposed in this doc
#[repr(u16)]
pub enum CoreColour { NonDashPrefixed, PathPrefixed, CrlfFree, ShellAtom, ListCanonical,
                      RegexLiteral, PathNormalised, PathBounded, HeaderTokenSafe, HtmlEscaped,
                      UrlEncoded, IpAddress, Port, Fqdn, PathJoined }      // closed, exhaustive
pub struct TaintColourId(u16);           // < CORE_COUNT is a CoreColour; above is the image's table
pub struct ColourSet { inline: u64, spill: Option<Box<[u64]>> }   // a bitset over ids
pub struct ColourRow { id: TaintColourId, name: &'static str, implies: ColourSet,
                       concat: ConcatRule, library: Option<LibraryId> }
pub struct OriginId(u16);                // Client, Channel, Env, Argv, User, Secret, then packs
pub struct TaintFact { origins: OriginSet, colours: ColourSet }
pub enum CoreSinkKind { Code, Shell, Path, Option, Network, Interp, Regex, Numeric,
                        Output, Log, Header, Html, Redirect }               // closed
pub struct SinkKindId(u16);
pub struct SinkRow { id: SinkKindId, safe: ColourSet, origins: OriginSet,
                     discloses: bool, code: Facet<DiagCode>, severity: Severity }
pub struct TaintTable { colours: Box<[ColourRow]>, origins: Box<[OriginRow]>, sinks: Box<[SinkRow]> }
```

- **Exhaustiveness stays.** A consumer that must treat each core colour or sink kind deliberately (`compiler_colour_atom` today) matches on `CoreColour` or `CoreSinkKind`. Everything else (hover labels, explorer names, the catalogue) iterates `TaintTable`, so there is one list and no copy to forget.
- **The compiler's bitflags go.** `TaintLattice.colours` becomes a `ColourSet` read from the table, and `reg_colour` (`registry_colours.rs:220`) is deleted. The 64 inline bits cover the core and 49 pack colours without allocation.
- **Command rows** become `taint: &'static [TaintRow]` on `CommandSpec` and `SubCommand`, with `TaintRow::{Origin, Sink, Adds, Refines, Clean, Transfer}`, each with an optional `when: CheckRule` and the word it names.

### Field migration

| Today | Where | New form |
|---|---|---|
| `taint_output_sink: Some("T101")` | `spec.rs:957` | `arg … -sink output` |
| `taint_output_sink: Some("IRULE300N")` | same | `-sink html`, `header`, `redirect` |
| `taint_output_sink_subcommands` | `spec.rs:963` | the `-sink` row on the `subcommand` |
| `taint_log_sink` | `spec.rs:967` | `-sink log` |
| `taint_network_sink_args` | `spec.rs:973` | `arg N -sink network`; `Some(&[])` becomes `arg * -sink network` |
| `taint_code_sink_args` | `spec.rs:989` | `arg N -sink code`, except `open`'s `fileName`, which is `-sink pipeline -sink path` (393m) |
| `taint_interp_eval_subcommands` | `spec.rs:994` | `-sink interp` on each subcommand |
| `taint_source` | `spec.rs:1005` | `result -origin O ?-colour C?` |
| `taint_transform` | `spec.rs:1010` | `result -adds C` |
| `taint_transform_when` | `spec.rs:1022` | `-when {native ID}` |
| `taint_double_encode_colour` | `spec.rs:1027` | `arg N -double-encodes C` |
| `taint_sink_safe_colour` | `spec.rs:1032` | `-safe+ C` on the command's sink row |
| `taint_sink_gate` | `spec.rs:1046` | `-sink … -when PRED` (rule `SinkWhen`) |
| `taint_numeric_coercion` | `spec.rs:1052` | `-sink numeric -when {present -integer}` |
| `taint` (completeness) | `spec.rs:1059` | `taint -complete …`, unchanged |
| `credential_options` | `spec.rs:1063` | `option -headers -secret` |
| `sensitive_headers` | `spec.rs:1070` | `header-class sensitive {…}` plus `-secret-header-of {arg N}` |
| `setter_constraints` | `spec.rs:1075` | a `check` rule over the setter form |
| `callback_taint_inputs` | `spec.rs:483` | `-callback-origin {%P user}` |
| `Traits::TAINT_SOURCE*`, `TAINT_SINK`, `TAINTS_VAR_WRITES` | `traits.rs:557-569` | derived from the rows |
| `ResolvedInvocation::taint_source`, `taint_transform` | `resolved_invocation.rs:187-189` | `taint: &[TaintRow]` of the selected form |
| `SpecialVarSpec::read_taint` | `special_vars.rs:348` | `variable NAME -origin O` |

### The round-trip gate

332's gate renders every `CommandSpec` to SpecTcl 3 and loads it back. For
taint it compares `TaintRow` slices after sorting and the `TaintTable` by
name, so a colour that a pack declares and a core colour can't alias. The 2.x
shim maps each old field to the rows above and keeps `TAINTED` as "origin
`unknown`", so existing packs load unchanged.

## Consumers

- **Diagnostics.** One emitter reads `SinkRow`. T107 ("tainted value in an embedded SQL range") and T108 ("secret reaches an output, log, header or network sink") are new; T100–T106 and IRULE3001–3004 keep their codes through `SinkRow::code`.
- **Hover** on a variable shows origins and colours by name from the table, for example `tainted (channel): crlf-free, shell-atom`. Today it shows 13 labels (`hover/variables.rs:518`).
- **Code actions.** A sink warning offers each registered sanitiser whose `-adds` covers the sink's `-safe`, ranked by library availability at the position (308). For T107 it offers the bind rewrite, `"…'$x'"` to `{… :x}`.
- **Optimiser and minifier.** A call with an `-adds`, `refines` or `-clean` row is a taint barrier. A rewrite may not remove it while its result reaches a sink, or move a sink above it. The check is mechanical: the sink facts before and after a rewrite must be equal (step 393h).
- **Explorer and MCP.** The `taint` view gains per-proc summaries (today only `::top` facts, `tcl explore --show taint`) and the table itself. MCP's `TAINTED_REFS` goes (360).
- **iRules connection graph and test framework (360).** Field origins colour the graph's edges, and the simulator runs with taint mode on (below).
- **Spec Studio** edits colours, origins and sinks as table forms; `render_rs.rs:369` stops mapping a single `taintColour` type.

## Worked examples

### 1. `exec` with one argv word

**Source:**
```tcl
set arg [lindex $argv 0]
catch {exec echo hello $arg} out
puts "out=<$out> exists=[file exists stolen.txt]"
```

**Result:**
```text
$ tclsh8.4 ex1r.tcl '>stolen.txt'
out=<> exists=1
$ tclsh9.1 ex1r.tcl '>stolen.txt'
out=<> exists=1
$ jimsh ex1r.tcl '>stolen.txt'
out=<> exists=1
$ tcl diag ex1r.tcl
ex1r.tcl:2:24: warning T100     Tainted variable $arg flows into exec; possible code injection
ex1r.tcl:3:6: warning T101     Tainted variable $out flows into puts; output may contain injected content
```

No shell runs, yet one word redirects `exec`'s output into a file. This is why
the sink is `shell`, not `code`, and why `shell-atom` (`exec_.rs:133`) must
exclude a leading `<`, `>`, `|` or `2>`.

**Bytecode (tclsh 9.1.0):**
```text
  Command 3: "exec echo hello $arg"
    (27) push 2 	# "exec"
    (32) push 3 	# "echo"
    (37) push 4 	# "hello"
    (42) push 0 	# "arg"
    (47) loadStk 
    (48) invokeStk 4 
```

This is the second line without its `catch`. `invokeStk 4` is where the
run-time mode checks the `shell` sink; with `"echo $arg"` a `strcat` comes
first, and that is where the `concat` rules apply.

### 2. SQL through `db eval`

**Source:**
```tcl
# sqlite3 is not installed for any tclsh here; this stand-in prints the SQL text db eval receives
proc db {sub sql} { puts "db $sub <- $sql" }
set x [lindex $argv 0]
db eval "SELECT name FROM users WHERE name = '$x'"
db eval {SELECT name FROM users WHERE name = :x}
```

**In memory:**
```rust
// design sketch: proposed in this doc and 390 area D
SubCommand { name: "eval", taint: &[TaintRow::Sink { word: Word::Arg(0), kind: SinkKindId(/* sql */ 13),
             embedded: Some(EmbeddedLanguage::Sql), when: None }], .. }
SinkRow { name: "sql", safe: ColourSet::of(&["sql.bound"]), code: Facet::one(DiagCode::T107), .. }
```

**Result:**
```text
$ tclsh9.1 ex2.tcl "x' OR '1'='1"
db eval <- SELECT name FROM users WHERE name = 'x' OR '1'='1'
db eval <- SELECT name FROM users WHERE name = :x
$ tcl diag ex2.tcl
no diagnostics
```

tclsh 8.4 and jimsh print the same. Python's sqlite3 3.53.1 runs that first
string against a two-row table and returns both rows. The sink is a Tcl
substitution inside the `-embedded sql` word: `$x` in a quoted word is one,
while `:x`, and also `$x` inside a braced word, are SQLite bind parameters.
Today `db` is unknown, so nothing fires.

### 3. `subst` with and without `-nocommands`

**Source:**
```tcl
array set a {}
set x {$a([puts INJECTED])}
puts [catch {subst -nocommands $x} m]:$m
```

**Result:**
```text
$ tclsh8.4 ex4b.tcl          (8.6, 9.0, 9.1 and jimsh print the same)
INJECTED
1:can't read "a()": no such element in array
$ tcl diag --source 'set x [gets stdin]
subst -nocommands $x'
<inline:1>:2:19: warning W102     subst with a variable argument enables code injection: any $var in the string will be evaluated. …
```

`-nocommands` still runs the command in an array index. The analyser drops
T100 because the gate says no command substitution happens. The new `-when`
keeps the sink unless both `-nocommands` and `-novariables` are present.

**Bytecode (tclsh 9.1.0):**
```text
  Command 3: "subst -nocommands $x..."
    (15) push 0 	# "subst"
    (20) push 1 	# "-nocommands"
    (25) loadScalar %v0 	# var "x"
    (30) invokeStk 3 
```

Neither form is compiled inline when the template is a variable, so the run-time
check sits on `invokeStk`.

### 4. A sanitiser through a proc summary

**Source:**
```tcl
proc oneline {s} {
    return [string map {"\r" "" "\n" ""} $s]
}
set x [gets stdin]
puts [oneline $x]
```

**Bytecode (tclsh 9.1.0):**
```text
  Command 2: "string map {\"\r\" \"\" \"\n\" ..."
    (0) push 0 	# "::tcl::string::map"
    (5) push 1 	# "\"\r\" \"\" \"\n\" \"..."
    (10) loadScalar %v0 	# var "s"
    (15) invokeStk 3 
    (20) done 
```

**Result:**
```text
$ tcl diag p1.tcl
p1.tcl:5:6: warning T101     Tainted variable $x flows into puts; output may contain injected content
$ tcl diag --source 'set x [gets stdin]
puts [string map {"\r" "" "\n" ""} $x]'
no diagnostics
```

Inline, the condition proves `crlf-free`; through the proc it is lost, because
each `TaintBasis` run seeds a colour and asks what survives, never what the
body adds. The gen/kill summary records `adds: crlf-free`, and the T101 goes.

### 5. iRules header injection (design sketch)

**Source:**
```tcl
when HTTP_REQUEST {
    set l [HTTP::host]
    HTTP::header insert X-L [string map {"\r" "" "\n" ""} $l]
}
```

**In memory:**
```rust
// design sketch: proposed in this doc and 360
Field { name: "http.request.headers", origin: OriginId::CLIENT, .. }   // HTTP::host reads it
TaintFact { origins: {client}, colours: {crlf-free} }                 // after string map
SinkRow { name: "header", safe: ColourSet::of(&["crlf-free"]), code: Facet::one(DiagCode::Irule3002), .. }
```

**Result:**
```text
$ tcl diag --dialect f5-irules a.irul
a.irul:3:5: warning IRULE3002 Tainted variable $l in HTTP header/cookie value (HTTP::header insert); risk of header injection
```

With `set m [string map … $l]; HTTP::header insert X-L $m` there is no warning,
so the inline form is a false positive (*Bugs*). There is no appliance run.

### 6. A secret reaching `puts`

**Source:**
```tcl
set tok $::env(API_TOKEN)
set hdrs [list Authorization "Bearer $tok"]
puts "request headers: $hdrs"
```

**Result:**
```text
$ API_TOKEN=s3cr3t tclsh9.1 ex6.tcl      (tclsh8.4, jimsh and tclvm print the same)
request headers: Authorization {Bearer s3cr3t}
$ tcl diag ex6.tcl
ex6.tcl:3:6: warning T101     Tainted variable $hdrs flows into puts; output may contain injected content
```

The warning is right for the wrong reason. Under this design, `variable env
-origin env` plus `header-class sensitive {authorization}` gives the list
element the `secret` origin, and `puts` is `-discloses`, so T108 reads "secret
from `env(API_TOKEN)` reaches `puts`".

### 7. Validators that are not

**Source:**
```tcl
foreach v [list -5 " 5" "5\n" "\n5\n" "12\n" 0x1F 1_000 +3 "" 007] {
  set i [string is integer -strict $v]; set d [string is digit -strict $v]; set a [string is alnum -strict $v]
  puts [format "%-8s integer=%s digit=%s alnum=%s" [string map {"\n" \\n} "<$v>"] $i $d $a]
}
puts "regexp -line: [regexp -line {^[a-z]+$} "abc\nrm -rf"]"
puts "regexp -lineanchor: [catch {regexp -lineanchor {^[a-z]+$} "abc\nrm -rf"} r] $r"
puts "regexp plain: [regexp {^[a-z]+$} "abc\nrm -rf"]"
set x "1; touch /tmp/g1-pwn"; set force 1
if {[string is integer -strict $x] || $force} { puts "or-branch ran with x=<$x>" }
set t [string map {"\r" "" "\n" ""} {$x}]
set x "A\nB"
puts "subst: [string map {"\n" \\n} [subst -nobackslashes -nocommands $t]]"
```

**Result:**
```text
$ tclsh8.6 validate.tcl      (tclsh9.1 the same, except 1_000 is an integer there)
<-5>     integer=1 digit=0 alnum=0
< 5>     integer=1 digit=0 alnum=0
<5\n>    integer=1 digit=0 alnum=0
<\n5\n>  integer=1 digit=0 alnum=0
<12\n>   integer=1 digit=0 alnum=0
<0x1F>   integer=1 digit=0 alnum=1
<1_000>  integer=0 digit=0 alnum=0
<+3>     integer=1 digit=0 alnum=0
<>       integer=0 digit=0 alnum=0
<007>    integer=1 digit=1 alnum=1
regexp -line: 1
regexp -lineanchor: 0 1
regexp plain: 0
or-branch ran with x=<1; touch /tmp/g1-pwn>
subst: A\nB
$ tmp/jimtcl-oracle/jimsh validate.tcl
(as tclsh8.6, except regexp -lineanchor: 0 0)
```

Every line breaks one of the old rules. `integer` accepts a leading `-`, white space and a newline, so it proves none of `non-dash-prefixed`, `shell-atom` or `crlf-free`; `digit` and `alnum` with `-strict` do. `-line` lets `^…$` match one line of a multi-line value. The `||` arm runs with a value no validator passed. And `$t` is `crlf-free`, yet `subst` of it brings in `$x`'s newline, so a non-literal template keeps no colour. Under this design each of these keeps its T100 or T101.

## Taint at run time: the VM and the runtime

No design under `docs/design/runtime/`, nor `compiler/vm-tcl-9-1.md`,
`compiler/bytecode-image.md` or 334, mentions taint (`rg -il taint` finds none),
and `rust/tcl-vm` has no taint code. The only hits are Jim's `tainted`
`info` probe strings (`tcl-vm/src/cmd_info/native_jim.rs:258`).

### Recommendations

1. **A build feature and a mode.** The `taint` cargo feature in `tcl-vm` and `runtime/rust` adds the code. Without it nothing changes, so release WASM builds cost nothing. With it, `tclvm --taint=off|warn|enforce` picks the mode. With `off`, each invoke costs one test of a per-command `has_sink` bit, precomputed when the command is registered.
2. **Colours live beside the value, not in it.**
   - Each object gets a feature-gated `taint: Cell<TaintTag>` (a `u32`, 0 meaning clean). The runtime puts it in `ObjectAuxiliary` (`runtime/rust/src/obj.rs:251`), outside the ABI `TclObj` header (`obj.rs:240`); the VM puts it on `Obj` (`tcl-vm/src/value.rs:319`).
   - The tag indexes an interned, append-only `TaintFact` table per interpreter. Distinct facts are few, so the table stays small.
   - The tag is not a reference: no retain and no release. The refcount contract and MM-B are unchanged, with one added note: duplicating an object copies its tag.
   - **Shared and literal values.** Literals are always clean. No tag write (a source, an `-adds` row or propagation) colours an object in place when it is shared: it duplicates first, the same rule as Tcl's copy-on-write `Tcl_IsShared`. So one literal `stdin`, or an interned empty string, never picks up a colour from another use.
3. **One table.** The VM reads the same `TaintTable` and `TaintRow`s from the image that the analyser reads. Sources and `-adds` rows run after a successful invoke. Sinks are checked before the invoke, against the selected form. Propagation is conservative: an unrowed command's result takes the union of its arguments' origins and no colours, and `strcat`, `concat`, `list`, `lappend`, `append`, `dict set`, `format`, `string map` and `subst` follow each colour's `concat` rule. Refinement (`refines`) does not run at run time: the VM sees the validator's result value, not the branch, so at a sink it tests the decidable `-safe` colours on the actual string before reporting (*Review of 1 December 2026: unsound rules*, *Run-time taint*).
4. **A violation is a typed error.** `enforce` raises `TAINT SINK <kind> <origin>` with the message `tainted value (client) reaches header sink without crlf-free`. This is a 392 `errorclass TAINT`, so `catch` and `try … trap {TAINT SINK}` see it. `warn` writes the same line through `::tcl::taint::report`, which by default goes to stderr, and the call goes ahead.
5. **Conformance stays green.** With `off` the code path is unchanged. With `warn`, results must be byte-identical to C Tcl. The conformance harness (`tcl-conformance-harness.md`) gains a warn-mode lane over the same corpus, which compares stdout and results with C and sends reports to a side file. Only `enforce` may change a result, and only where a sink fires.
6. **Compiled code.**
   - Codegen reads no taint facts. 334's "facts only" list (`334-spectcl-codegen-vm-runtime.md:196`) gains one VM-use row: sink rows at dispatch.
   - The optimiser and minifier keep the barrier rule above. A compiled inline form of a sink command, such as `expr` or `string map`, calls the same check in taint builds.
   - tbcx images carry no taint, because taint is run-time state.
7. **Jim and iRules.** Jim mode uses the Jim facets, so it has no `interp` sink and no 9.1 `subst` switches. The iRules simulator (360) runs with `enforce`, and its findings say "simulator". The appliance has no taint mode, so no claim is made about BIG-IP behaviour.

### Uses

- **The iRules test framework** checks every simulated path dynamically. A `TAINT SINK header client` error becomes a failing case with the path that reached it.
- **The differential fuzzer** (`rust/tcl-fuzz`, `contracts/differential-fuzzing.md`) runs `tclvm --taint=warn` beside the analyser on each seed. A static warning that no run confirms is a false-positive candidate. A run-time report with no static warning is a confirmed false negative, like the `foreach` one below.
- **Safe and child interpreters** (`runtime/child-interp.md` section 6). Each interpreter keeps its own fact table. A value crossing `interp alias` or `interp eval` keeps its tag, so a parent can't launder taint through a child.
- **Tcl hook bodies** (313) run in the VM with their input words tagged from the analyser's static facts, so a hook that echoes a tainted word into a fix template is caught. This needs the run-time tag (item 475, deferred with the engine items): until it lands, rung-4 hooks run untagged.

```mermaid
flowchart LR
  gets["invoke gets stdin"] --> tagS["result duplicated if shared, tag = origins channel"]
  tagS --> store["set x: tag copied with the reference, no retain"]
  store --> op["strcat or format: tag from concat rules"]
  op --> inv{"invoke a command with has_sink"}
  inv -- "no sink row" --> res["result: union of origins, no colours"]
  inv -- "sink row, safe colour present" --> ok["call proceeds"]
  inv -- "sink row, colour missing" --> mode{"mode"}
  mode -- "warn" --> rep["report to ::tcl::taint::report, call proceeds"]
  mode -- "enforce" --> err["error TAINT SINK kind origin"]
```

### Worked example: `enforce` mode (design sketch for tclvm)

**Source:**
```tcl
set cmd [lindex $argv 0]
set safe [list string toupper $cmd]
foreach script [list $safe $cmd] {
    if {[catch {eval $script} m o]} {
        puts "error: $m ec=[dict get $o -errorcode]"
    } else {
        puts "ran: $m"
    }
}
```

**Result:**
```text
$ tclsh9.1 rt1.tcl 'string toupper pwned'     (tclsh8.5, jimsh and today's tclvm print the same)
ran: STRING TOUPPER PWNED
ran: PWNED
$ tclvm --taint=enforce rt1.tcl 'string toupper pwned'     (design sketch: no such flag yet)
ran: STRING TOUPPER PWNED
error: tainted value (argv) reaches code sink without list-canonical ec=TAINT SINK code argv
$ tcl diag rt1.tcl
rt1.tcl:4:22: warning W101     eval with substituted arguments risks code injection. …
```

`$safe` is `list-canonical`, so `eval` runs it. `$cmd` is not, so `enforce`
raises. The analyser reports only W101, which is exactly the false negative
the fuzzer lane would confirm. Re-run on `960bb90f`, the loss is not
`foreach` (bug 9 is fixed) but the `eval` inside `catch` inside the `if`
condition (*Bugs* 34).

## Value shape, advisory twins and trust

Added 1 December 2026 from [issue 2555](https://github.com/bitwisecook/tcl-lsp/issues/2555).
The issue's script draws W103 at `open`:

```tcl
set targetdir [file normalize [if {[llength $argv] >= 1} {
    lindex $argv 0
} else {
    file join [file dirname [info script]] grill
}]]

file mkdir $targetdir
set foobar [open [file join $targetdir foo_bar.txt] w]
puts $foobar "foo bar"
close $foobar
```

```text
$ tcl diag issue.tcl
issue.tcl:8:18: warning W103     open with a dynamic argument (variable or command substitution): if the value starts with "|", it will execute a command pipeline. Validate input or use explicit I/O commands.
$ tcl dataflow issue.tcl
dataflow: taintWarnings=0 taintedVars=0 pure=0 impure=0
```

No value reaching `open` can begin with `|`: `file normalize` never returns a
`|`-led value, and `file join` keeps a leading `|` only from an argument that
has one ([evidence](../../../../evidence/tcl/path-result-lead-and-pipeline-open.md),
Tcl 8.4–9.1 and Jim, with two exceptions found later: Tcl 8.4's `~` expansion
and Jim's `./` handling, *The path rows have exceptions*). The design as written would not fix this, and would
move the finding to T100. Five changes follow, and the issue's suggestion of
profiles fits the origin model as trust sets.

### A second must-set: shape

W103 is not a taint finding. It fires on any non-literal word, whatever its
origin; `taintedVars=0` above. 393's colours are a must-set over the *tainted*
contributors only, and a clean value is the join identity
(`tcl-compiler/src/taint.rs:315-346`). That rule is right for sinks: a literal
the author wrote on one arm must not strip a mitigation from the attacker's
value on the other. But it means a clean value carries no proved property at
all, so nothing can prove an origin-free check wrong.

The fact gains a third component:

```rust
// design sketch
pub struct TaintFact {
    origins: OriginSet,   // may: where the value may have come from
    colours: ColourSet,   // must, over tainted contributors: sinks read this
    shape:   ColourSet,   // must, over every contributor: advisories read this
}
```

- **Contributors.** A literal contributes the colours its cooked text satisfies, decided by each colour's classifier (a `check` predicate over a known string, or `-native ID` for the core). A rowed command contributes its `-adds` and `-keeps` (below). Everything else contributes the empty set: an unrowed command, an unseen-call clobber (`SsaFunction::value_clobbers`), a linked cell without a frame-effect summary, a dynamic-key array element, an expanded `{*}` word and a command whose target is not proved.
- **Join** is closed intersection over every input, tainted or clean.
- **Invariant:** origins non-empty implies `shape ⊆ colours`, since `colours` intersects over a subset of the same inputs. Tests assert it at every program point of the taint corpus.

Why two sets and not one: in
`if {$verbose} {set f -v} else {set f [TCP::client_port]}`, `colours` keeps
`non-dash-prefixed` from the port's `port` colour (digits only, measured on
21.1), so T102 stays silent, which is right because the client cannot inject
an option. `shape` loses it to the literal `-v`, so W304 fires, which is also
right because `$f` may be read as an option.

### Lead colours and the empty string

A colour about a value's first character is decided by the first *non-empty*
part of a concatenation, not the first part: `"$a$b"` with `a` empty begins
with `b`'s first character, and `file join "" "|x"` is `|x`. So `concat first`
is unsound for any such colour the empty string has, and `all` is too weak:
under `all`, `"/tmp/[pid]"` loses `non-pipe-prefixed` to the unrowed `[pid]`.

- **`non-empty`** is a core colour with `concat any`: a concatenation is non-empty when any part is. A literal's classifier decides it from its text.
- **`concat lead`** replaces `first`: the concatenation has `C` when every part up to and including the first `non-empty` part has `C`, or when every part has `C`. It is sound for any colour about the first character: the first non-empty part decides that character, and the parts before it are empty. `"/tmp/[pid]"` keeps `non-pipe-prefixed` from the non-empty literal `/tmp/`.
- **A clean part counts by its shape.** The clean-is-identity rule is for joining alternatives at a merge, not for the parts of one value. In `concat lead`, a clean part has `C` when its `shape` has it, and a tainted part when its `colours` have it, for both sets. So `open "/tmp/$x"` with a tainted `x` keeps `non-pipe-prefixed` in `colours` and draws no T100 (*Bugs* 13): the author's `/tmp/` decides the first character, whatever `x` holds. `concat all` keeps today's reading for `colours` (tainted parts only), because a CR or LF the author wrote is not an injection.
- **`path-prefixed`** implies `non-empty`, so `"/$x"` keeps it as `first` did. No iRules getter earns it: `HTTP::uri` and `HTTP::path` can be `http://h/x`, `*` or `//evil.example/x` (*The appliance answers for iRules getters*).
- **`path-normalised` does not imply `non-empty`.** `file normalize ""` is `""` on Tcl 8.4–9.1 (Jim raises instead), so `"[file normalize $a]$b"` has `non-pipe-prefixed` only if `$b` has it too.
- **`non-dash-prefixed`** is spelt today as "starts with a non-`-` literal", which makes it imply `non-empty`, so `path-normalised` cannot imply it and `file delete [file normalize $x]` keeps its T102 and W304. Whether an empty word can be read as an option is decision D34.

### Result transfers for commands that are not concatenation

`-adds` alone cannot express `file join`. Its result keeps a property of its
inputs without being their concatenation: a later absolute argument replaces
the earlier ones (`file join /safe /etc/passwd` is `/etc/passwd`). So:

```spectcl
command {file normalize} { result -adds path-normalised }        ;# implies non-pipe-prefixed
command {file join}      { result -adds path-joined -keeps non-pipe-prefixed -from {arg *} }
```

- `-keeps C -from WORDS` says that the result has `C` when every named word has it, for both `colours` and `shape`. Without `-keeps`, a rowed result keeps nothing but its `-adds`, as `shape_unproven` does today.
- `file join` keeps `non-pipe-prefixed` because a `|`-led argument is relative (`file pathtype "|x"`), so an absolute argument that replaces the earlier ones never begins with `|`. It does not keep `path-prefixed`: on Windows a later `C:/` argument replaces a leading `/`, and Windows is not in the evidence.
- `file tail`, `file dirname` and `file rootname` keep nothing: `file tail "/safe/|cmd"` is `|cmd`. This is why `returns_path` cannot be the proof.

### Sinks: `open` is a pipeline sink and a path sink

Today `open`'s `fileName` is in `taint_code_sink_args`, and the field
migration maps that to `-sink code`, whose `-safe` is `list-canonical`. That
is wrong twice over:

- **`list` does not stop a pipeline.** `list "|true"` is `|true`, and `open [list "|echo"] r` runs `echo` (evidence `OPEN_LIST_NOSPACE`). Only a value with a space happens to be braced.
- **The real proof is not accepted.** `open [file join [file normalize $x] y]` draws T100 today, and would under the `code` sink.

The new core sink `pipeline` has `-safe non-pipe-prefixed`, and `open`'s
`fileName` carries two sinks: `pipeline` for the `|` hazard and `path` for
reading or writing an arbitrary file. `-sink` may repeat on one word.

The `path` sink's `-safe` drops `path-normalised`. Normalising is not
containment: `file normalize /tmp/../etc/passwd` is `/etc/passwd`. Only
`path-bounded`, earned by a guard over the normalised value, is safe. Today's
softer W313 wording for a normalised path ("verify it stays within the
intended directory") stays as wording, not as suppression.

### Advisory twins

Most taint sinks have an origin-free twin that fires on any non-literal word.
Today both fire on the same word (*Bugs* 15):

| Sink kind | Tainted code | Advisory code | Command words, today |
|---|---|---|---|
| `pipeline` | T100 | W103 | `open` `fileName` |
| `code` | T100 | W300 | `source` `fileName` |
| `option` | T102 | W304 | option-bearing commands without `--` |

A sink row gains `-advisory CODE`, and an `arg … -sink K -advisory CODE`
overrides it per word. The emitter reads one `SinkRow` and decides once per
word and sink:

1. Origins are non-empty, hostile under the trust set below, and `colours` holds no `-safe` colour: report the tainted code.
2. Otherwise, if the word is not a literal and `shape` holds no `-safe` colour: report the advisory code.
3. Otherwise report nothing.

So a word gets at most one finding per sink. With `shape` computed over SSA,
the issue's script draws neither W103 nor T100 at `open`: `targetdir` is `path-normalised` on both
arms, and `file join` keeps `non-pipe-prefixed` from it and from the literal
`foo_bar.txt`. `open "/tmp/[pid]"` draws nothing either, because its leading
literal `/tmp/` is `non-empty` and gives the whole word `non-pipe-prefixed` under `concat lead`.

### Following the proof

Each shape claim is a proof obligation, and the design names where each one
is discharged:

1. **Every row carries evidence.** An `-adds`, `-keeps`, `implies`, `lead` row or literal classifier needs an execution-evidence file covering each release its facet claims, with Jim as its own facet. A sanitiser row also needs a source for the command itself (its vendor page or an appliance run), not a namespace index or an empty `source`: four HTML "encoders" and two URI encoders that BIG-IP does not have were trusted as sanitisers (*Bugs* 39). A release the evidence does not cover gets no colour from the row, so the row abstains there. The rows above cite [path-result-lead-and-pipeline-open](../../../../evidence/tcl/path-result-lead-and-pipeline-open.md). Windows is not covered, so the core rows are facet-restricted to non-Windows platforms until it is.
2. **Facts follow SSA, not the walk.** `shape` and `colours` are evaluated at a word's reaching definitions. A phi intersects its inputs. A cycle is the greatest fixpoint seeded from its acyclic definitions, which is sound because every value on a cycle comes from one of them. The analyser's walk-order constant tracking (`set_const_string`, `analyser/scope/constant_values.rs`) is not a basis for a shape claim. In `set p [file normalize x]; while 1 { open $p; set p [gets stdin] }` the walk sees `open` before the second write.
3. **Identity before facts.** `-adds` and `-keeps` apply only at a call whose target is proved to be the row's command, which is today's rule in `classify_substitution_taint` (`taint/substitution_taint.rs`). A `proc file` or a `rename` withdraws them.
4. **Words decompose in source order.** A word's shape comes from its executable parts by each colour's `concat` rule, over cooked text, so a backslash-led literal is classified by its value, not its spelling.
5. **Shape claims are checkable at run time.** Unlike `sql.bound`, a lead colour, `crlf-free` and `shell-atom` are decidable predicates of the string. In taint builds, `warn` mode (393x2) also checks every claimed `shape` colour against the actual value at a sink, and the fuzzer lane (393x5) reports any violation as an unsound row. This is the run-time oracle for every row in step 1.

### Trust sets: the issue's suggestion of profiles

The issue asks for presets for scripts that only ever run in a trusted
context. Origins make that a fact about inputs, not a list of codes to mute:

- **The trust set** is the set of origins treated as hostile. (Revised by *Origins: `stdin` and `env` are not local input*: `trusted-local` trusts only `argv` and `user`.) A sink's `-origins any` means any hostile origin. A trusted origin still flows, still shows in hover, and still makes a value non-literal for the advisory tier.
- **Presets**:
  - `default`: every origin hostile, advisories on.
  - `trusted-local`: `argv` and `user` trusted, advisories off. For scripts run by their own author. `env` and `channel` (stdin included) stay hostile: under CGI and inetd they carry the network.
  - `strict`: every origin hostile, advisories at warning severity.

  `client`, `channel` and `secret` are never trusted by a preset; only an explicit setting can trust them.
- **Where they are set:** an LSP setting and a CLI flag over the existing per-code `tclLsp.diagnostics.*` and `tclLsp.diagnosticSeverity.*` settings, which keep the last word, and a file pragma (`# tcl-lsp: trust argv env`) for a script whose context the file itself knows.
- **Naming:** "profile" is taken by SpecTcl 3's iRules `profile` form (chapter 8), hence "trust set". The names and the defaults are decision D33.

Under `trusted-local`, the issue's script (whose only input is `argv`) draws no W103 and no W313 at
`file mkdir`. Under `default` it draws no W103 once `shape` lands, and W313 at
`file mkdir $targetdir` stays, because `argv` is hostile there and normalising
is not containment.

## Code sinks, callbacks and command heads

Added 1 December 2026 from a probe of this tree (`tcl diag` on `960bb90f`)
against real interpreters. Every finding below is either a
[Tcl run](../../../../evidence/tcl/taint-callback-positions-run-scripts.md)
([and this one](../../../../evidence/tcl/taint-code-sink-heads-and-numeric-results.md))
or an appliance answer already on file; *Bugs* 19–34 list the analyser's
current behaviour.

### Callback positions are sinks

A tainted script draws nothing at any of these positions (*Bugs* 19–21):
`after` (timed and `idle`), `namespace eval`, `namespace inscope`,
`trace add variable` callbacks, `lsort -command`, `regsub -command` (9.1),
`bind`, a widget `-command`, `fileevent`, `chan event`, `socket -server`,
`interp alias` targets, `tailcall`, a child interpreter's own `$i eval`, a
`proc` body, and the arms of `switch -glob` and `switch -regexp`. The evidence
runs eight of them on 8.6–9.1 and sees each run its script: `after`,
`after idle`, `namespace eval`, a `trace` callback, `lsort -command`, a `proc`
body, an `interp alias` target and a `switch -regexp` arm; the rest are
callback positions by their manual pages. 393's sink catalogue names commands one
at a time, so a position it does not name stays silent.

- **The inventory is the list.** The registry already has an authored inventory of every script and command-prefix position ([callback-surface-inventory.md](../../contracts/callback-surface-inventory.md), gated by `cargo xtask callback-inventory`). Every row of it is a sink: a script position is `-sink code`, a command-prefix position is `-sink command-prefix` (below), and a `proc`/`method` body is `-sink code` at definition.
- **The gate closes the gap.** `callback-inventory --check` also fails a projected surface with no sink row, unless a waiver in the inventory says why the interpreter never runs it. A callback cannot then arrive without a sink.

### Command heads

Calling a command whose name came from input is code execution, and the
analyser reports only W307 (dynamic command) for `$c arg`, `{*}$c` and
`[gets stdin] arg`, and nothing for `$o $method` (*Bugs* 22).

- **A new core sink, `command`,** applies to word 0 of every invocation, to an expanded word that can reach word 0, to the head element of a value at a `code` or `interp` sink, and to the head element of a command prefix. Its advisory twin is W307.
- **`-safe enumerated`.** No colour about a string's characters makes a command name safe. The value must be one of a literal set, a colour only validators earn: `expr {$c in {start stop}}`, a `switch -exact` arm with a literal pattern (on that arm), `dict exists LITERAL $c` and `lsearch -exact LITERAL $c >= 0`, each `-on true`.

### `list-canonical` is positional

`sink code -safe list-canonical` passes `eval [list $c evil.tcl]`, which with
`c` set to `source` sources the file on every release (evidence
`LIST_HEAD_CHOSEN`). Today's analyser special-cases the head
(`list_wrapped_arg_command_is_literal`, `sink_emission.rs`); the design row
does not. The `code`, `interp` and `command-prefix` sinks are safe only when
the value is `list-canonical` and its head element is safe at the `command`
sink, read from the element facts `-elements-from` keeps.

Concatenation needs its own rule. The safe idioms `eval puts [list $x]` and
`eval "puts [list $x]"` draw T100 today (*Bugs* 23), because neither `all`
nor `lead` says what joining lists does:

- **`concat list`** keeps `list-canonical` when every piece is a canonical list and each boundary between pieces is list whitespace. `eval`, `uplevel`, `namespace eval` and `concat` join their arguments that way, and an interpolation qualifies when each literal piece is itself a canonical list that ends (or begins) with whitespace at each boundary with a substituted piece. On 8.4–9.1 and Jim, `concat puts [list $x]` and `"puts [list $x]"` are the same string, and `list` round-trips `#c`, `a;b`, a newline, `{`, `}`, `\`, `$y`, `[exit 3]`, the empty string and a space (evidence `EVAL_ARGS_CONCAT`, `EVAL_STRING_LIST`, `LIST_ROUNDTRIP`).
- The head element of the joined value is the head of its first non-empty piece, so `eval puts [list $x]` has the literal head `puts`.

### Expansion

`{*}$x` at a sink makes each element a word at that position. Today
`exec {*}$x`, `interp alias {} q {} {*}$x` and `tailcall {*}$x` draw nothing
(*Bugs* 24). An expanded value's element facts apply to every position it can
reach, including word 0 when nothing precedes it, so `exec {*}$x` is a `shell`
sink for every element and `{*}$c` alone is a `command` sink.

### Numeric results are not clean

393 keeps `is_sanitiser`'s rule that a numeric result is clean (`result -clean`
for `string length`; the default for a numeric `returns`). Dropping the
origins is unsound for the `option` sink: `expr {int($x)}`, `scan $x %d n`,
`string first` and `lsearch` all return `-1`, and `exec tail [expr {int($x)}] f`
runs `tail -1` on every release (evidence `INT_NEGATIVE`,
`TAIL_NEGATIVE_OPTION`, `SCAN_D_NEGATIVE`). It is also too blunt the other
way: today `incr x`, `int()`, `scan %d` and `format %d` keep the full taint, so
`exec sleep $n` draws T100 (*Bugs* 25).

- **A `numeric` core colour** replaces `-clean`: the text of a Tcl number (sign, digits, `.`, `e`, `Inf`, `NaN`), which implies `non-empty`, `crlf-free`, `shell-atom`, `non-pipe-prefixed` and `list-canonical`, but not `non-dash-prefixed`. The origins stay, so a sink that cares about the number's value can still fire. `exec sleep $n` is then safe at the `shell` sink, and `exec tail $n f` still draws T102.
- **`non-negative`** implies `numeric` and `non-dash-prefixed`, for results that cannot be negative, such as `string length` and `llength`.
- **`expr` results follow the root operator.** Arithmetic, comparison and logical operators and `int()`, `double()`, `round()`, `abs()`, `min()` and `max()` add `numeric`. `expr {$x}` returns its operand unchanged (`EXPR_IDENTITY_VAR` gives `1;rm`), so a bare operand, `?:` and string-valued functions pass the operand's fact.

### Refinement follows values, not names

393 refines "the named word's variable". Three probes show that is too narrow,
and one shows a refinement it misses (*Bugs* 26):

- **Copies.** `set y $x; if {[string is digit -strict $x]} { exec sleep $y }` draws T100. A refinement applies to the SSA value, so every name bound to the same version on that path is refined. It is sound because the names hold one value until either is written, which gives a new version.
- **`?:`.** `expr {[string is digit -strict $x] ? $x : 0}` draws T100; the arms of `?:` refine like the arms of `if`.
- **`switch`.** A `switch -exact` arm with a literal pattern earns `enumerated` and the pattern's character colours on that arm. A `switch -regexp` arm refines by `-adds-from-pattern` only when the pattern anchors both ends: `{^[0-9]+}` matches `1;rm` (evidence `SWITCH_REGEXP_BODY`).
- **`catch`.** After `if {[catch {expr {int($x)}} n]} return`, `n` holds the body's result on the fall-through, so it has `numeric`. The result variable of `catch` gets the body's result fact on the `-on false` arm.

### Stored origins

`table lookup` and `session lookup` return what another connection stored,
and `table lookup` draws nothing today (*Bugs* 27). A new core origin,
`stored`, attaches by `result -origin stored`. `static::` variables written in
an event and read in another already carry their origins (IRULE3002 fires);
`stored` covers the stores the analyser cannot see written.

### The appliance answers for iRules getters

[taint-getter-colours](../../../../evidence/bigip/questions/taint-getter-colours.md),
answered on 21.1 on 28 November 2026, contradicts four of 393's rows, and the
analyser has not applied it (*Bugs* 28):

- **`HTTP::uri` and `HTTP::path` are not `path-prefixed`.** `HTTP::uri` is `http://h/x` for an absolute-form request and `*` for `OPTIONS *`, and `//evil.example/x` and `/\evil.example/x` pass through both getters. `HTTP::redirect [HTTP::uri]` then sends `Location: //evil.example/x`, a redirect to another host. The getters keep `client` and gain no colour. `HTTP::redirect $u` with `u` from `HTTP::uri` draws nothing today.
- **The `redirect` sink's `-safe` is `origin-relative`,** a new colour: begins with `/` and its second character, if any, is neither `/` nor `\`. It is earned by an anchored validator, `regexp {^/(?:[^/\\]|$)} $u`, or by a getter proved to give it. Not by `string match`: Tcl's glob brackets have no negation, so `string match {/[!/\\]*} $u` is true for `//evil` and `/\evil` and false for `/a`, on 8.4–9.1 and Jim ([evidence](../../../../evidence/tcl/glob-bracket-has-no-negation.md)). `-adds-from-pattern` must never read a glob class as negated. `-normalized` gave `/evil.example/x` for both hostile requests, which is two samples, not a proof, so `HTTP::path -normalized` earns nothing until a probe covers it.
- **`ip-address` admits a route-domain suffix.** `IP::client_addr` is `10.99.0.80%99` in route domain 99. The colour's classifier allows `%` and digits after the address. It still implies `crlf-free`, `shell-atom` and `non-dash-prefixed`.
- **`SSL::sni name` reports configuration, not client input,** and `SSL::extensions` carries the client's bytes unchanged, control bytes included. Neither earns `fqdn`.

**There is no built-in HTML encoder** (D36, decided 2 December 2026). The
same answer says `HTML::encode` does not exist on 21.1, and that
`URI::encode_component` and `URI::escape` raise `invalid command name`. That
run's virtual server had no HTML profile, but the `HTML::` namespace of
21.1.0.1 build 0.0.26 has exactly four commands, `HTML::comment`,
`HTML::disable`, `HTML::enable` and `HTML::tag` (`HTML::tag attribute` is a
form of `HTML::tag`), according to the build's own extracted data, checked by the owner on 2 December 2026: TMM's command table (`irule-model-21.1.0.1-0.0.26/tmm-tclcmd.tsv`, where only these four have handler addresses), the command grammar (`irule-grammar-21.1.0.1-0.0.26/commands.txt`, lines 383–387) and the extracted man pages, none of which has `HTML::encode`. F5's
[HTML namespace page](https://clouddocs.f5.com/api/irules/HTML.html) agrees.
The profile does not add an encoder. The registry nevertheless rows
`HTML::encode` and three lookalikes with empty sources (`htmlencode`,
`html_encode`, `html_escape`), plus `URI::encode_component` and `URI::escape`,
each as a sanitiser (*Bugs* 39).

- **The rows go.** A rule that calls them is refused at load or fails at run time, and treating them as sanitisers silences IRULE3001 and IRULE3002 on a rule that does not work.
- **`html-escaped` is earned by a literal `string map`.** `string map {& &amp; < &lt; > &gt; {"} &quot; ' &#39;}` is single-pass, so it leaves no `<`, `>`, `"` or `'` and no `&` outside the five entities, and does not escape its own entities twice, on 8.4–9.1 and Jim ([evidence](../../../../evidence/tcl/string-map-html-escape-single-pass.md)). The row is `result -adds html-escaped -when {native MappingEscapesHtml}`, beside `MappingDeletesCrlf`; a map missing any of the five keys earns nothing (`PARTIAL_MAP` leaves the quotes). Today that idiom draws IRULE3001 (*Bugs* 39).
- **`html-escaped` does not imply `crlf-free`.** The same map leaves CR and LF in place; the deleted rows claimed both.

## Review of 1 December 2026: unsound rules

A cold read of this design against tclsh 8.4–9.1 and Jim found rules that
would hide a real injection. Each is checked in
[taint-design-review-shape-claims](../../../../evidence/tcl/taint-design-review-shape-claims.md)
unless marked as reasoning, and today's analyser behaviour is in *Bugs* 35–38.

### Lists run their elements

A canonical list guarantees one command with the given words. It does not stop
an element from being a script for the command the list names:
`eval [list if 1 $x]` runs `$x` (`LIST_IF_BODY`), and so do
`uplevel #0 [list eval $x]` and `after 0 [list uplevel #0 $x]`. Today's
analyser is silent on the first two (*Bugs* 35).

- **Re-dispatch.** At a `code`, `interp` or `command-prefix` sink, a `list-canonical` value with known element facts is checked as an invocation: element 0 at the `command` sink, and every other element at the sinks the named command's own row gives that position, recursively, so `if`, `eval`, `uplevel` and `apply` bodies are code sinks again. Without element facts, nothing is safe.
- **Tcl 8.4's `#`.** `list #x "\nscript\n"` is `#x {…}` on 8.4 and `{#x} {…}` on 8.5+ and Jim (`LIST_LEADING_HASH`). Evaluated as a list object it is harmless, but through its string form the `#` makes a comment and the script on the next line runs on 8.4 only (`LIST_LEADING_HASH_STRING_RUNS`). So on the 8.4 facet, which iRules share, `list-canonical` also requires that element 0 does not begin with `#`.

### Elements do not inherit the container's colours

The *Propagation* rows give `lindex`, `dict get`, `lassign`, `foreach`,
`lmap` and `dict for` "the container's fact when the key is unknown". A list
string with no LF and no leading `|` can hold `a⏎b` and `|echo pwned` as
elements, because list parsing undoes backslash escapes (`CONTAINER_LF`,
`ELEMENT_LF`, `ELEMENT_PIPE_LEAD`). Today `lassign` and `foreach` over a
value cleaned with `string map {"\r" "" "\n" ""}` draw no T101, where
`lindex` does (*Bugs* 36).

- An element whose own facts are unknown gets the container's **origins and no colours**. `list-canonical` containers are no exception until a proof shows list parsing of a canonical string cannot create CR or LF.
- **Weak updates for dynamic keys.** `dict create cmd /tmp/safe $k $evil` with `k` = `cmd` gives `cmd {|echo pwned}` (`DICT_KEY_OVERWRITE`). A write with a non-literal key (`dict create`, `dict set`, `set a($k)`, `array set`) joins its fact into every literal-key slot, and `dict create`'s positional element facts hold only when every key is a distinct literal.

### Formatting is not concatenation

393 says `format`, `concat`, `string map` and `subst` read the `concat` rule.
They are not plain concatenation (`FORMAT_C_PIPE`, `FORMAT_PRECISION`,
`CONCAT_TRIM`, `STRING_MAP_LEAD`):

- **`format`.** Only literal text and plain `%s` (no precision or width) are concat parts. `%c` yields any character, `|` and LF included; `%.0s` drops its argument, so `format {%.0s%s} /safe/ |x` is `|x`; a numeric conversion yields `numeric` (`%d` may begin with `-`).
- **The `concat` command** trims each argument, so `concat " " |x` is `|x`: `lead` skips whitespace-only parts, which are not `non-empty` for this purpose.
- **`string map`** keeps no lead colour unless its mapping is a literal whose replacement strings are known: `string map [list / |x] /tmp` is `|xtmp`.
- **`expr`** with `?:` returns its string operand (`EXPR_TERNARY`), consistent with 393p.

### `exec` words are not alike

`shell-atom` does not make `exec` safe: with `x` = `id`, which is alphanumeric,
`exec $x`, `exec sh -c $x` and `exec sh << $x` all run `id` on 8.4, 9.1 and
Jim (reviewer's run, not in the evidence file; reasoning beyond it is that
`sh -c` evaluates its argument). Today `if {[regexp {^[a-z]+$} $x]} { exec sh -c $x }`
and `if {[string is alnum -strict $x]} { exec $x }` draw no taint finding
(*Bugs* 37).

- **Positional sinks for `exec`.** argv0 and the word after `|` or `|&` are `command` sinks; the word after `<<` is data; the words after `<`, `>`, `>>`, `2>`, `>&`, `>@`, `<@` and their kin are `path` sinks; the rest are `shell` sinks, where `shell-atom` still applies.
- **Program-specific code arguments** (`sh -c`, `bash -c`, `python -c`, `ssh HOST CMD`, `su -c`) are declared by pack rows keyed on argv0, and are `code` sinks with no safe colour.

### Validators must not be fooled

- **Pattern syntax.** `-adds-from-pattern` reads `^…$` and maps its class. `(?n)^[a-z]+$` matches `abc⏎rm -rf` (Jim refuses to compile it), `^[a-z]+$|;` matches `abc;rm -rf /`, a class with `-` matches `-rf`, and `\x7c` in a class matches `|` (`REGEXP_*`). Accept only the exact form `^[CLASS]+$` with a class from a closed table of class texts; refuse any `(?…)`, `***` director, alternation, escape, collating or equivalence element. A class containing `-` never adds `non-dash-prefixed`. Glob brackets never negate (*The appliance answers for iRules getters*).
- **`regex-literal` is not `non-dash-prefixed`.** A `regsub`-quoted `-about` is still read as a switch by `regexp $q x m` (8.4–9.1 return `0 {}`; Jim refuses the option; `REGEX_LITERAL_DASH`). A pattern word is also an `option` sink unless `--` precedes it.
- **The value must not change between check and use.** The reviewer ran `upvar 0 x alias` writing through the alias after the check, and a read trace rewriting `x` on its second read; both ran the injected command (8.4–9.1 and Jim for the alias, 8.5–9.1 for the trace). A refinement applies only to a plain scalar `$name` operand (not `[string range $x 0 2]`, not a dynamic-key element), only when the variable has no link in the frame (`upvar`, `global`, `variable`, `namespace upvar`) and no `trace add variable` in reach, and an unseen call clobbers it as it clobbers `shape`. This tightens 393q: refining a version's copies is sound only under the same conditions.
- **Allow-lists.** `if {$x eq "ls"}` and `if {$x in {ls pwd}}` draw T100 and T102 today while the equivalent `switch -- $x {ls - pwd {…}}` is quiet (*Bugs* 37). `eq`, `==` and `in` against literals refine to `enumerated` and to the literal's shape.

### `subst` on 9.1

393's 9.1 gate is
`-when {any {present -commands} {present -variables} {not {any {present -backslashes} {present -nocommands}}}}`.
For `-nocommands` alone it is false, so the sink is suppressed, yet 9.1 runs
the command in `$a([…])` under `-nocommands`, `-commands` and `-variables`
(`SUBST_RAN`). Only `-nocommands -novariables` and `-backslashes` alone run
nothing. The 9.1 row is
`-when {not {any {all {present -nocommands} {present -novariables}} {all {present -backslashes} {not {present -commands}} {not {present -variables}}}}}`,
and a `versions` block's sink row replaces the base row rather than combining
with it, which also keeps `subst -backslashes $x` quiet on 9.1. A non-literal
template's origins are those of everything it can reach, globals, `env` and
commands included, not only "every variable in the frame".

### The path rows have exceptions

The W103 acceptance check must exercise Tcl 8.4 and a later release on the
same `file join` of a normalised base and a simple filename. W103 remains
where the 8.4 input could use tilde expansion. A proven non-pipe lead can
clear the pipeline warning and leaves the containment check independent.

*Value shape, advisory twins and trust* cited Tcl 8.4–9.1 and Jim for
`file normalize` and `file join`. Two inputs break that:

- **Tcl 8.4 expands `~` from `HOME`.** With `HOME` set to `|echo pwned`, `file normalize ~/x` and `file join [file normalize ~] y` begin with `|` on 8.4, and with `/` on 8.5–9.1 (`TILDE_*`). `path-normalised ⇒ non-pipe-prefixed` holds on the 8.4 facet only for an input proved not to begin with `~`.
- **Jim's `file join` drops `./`.** `file join ./|x` is `|x` on Jim and `./|x` on Tcl (`DOTSLASH_*`). Jim's facet has no `-keeps non-pipe-prefixed` on `file join`.
- **`file normalize` does not give `origin-relative`.** `file normalize /./evil.com` is `//evil.com` on 8.5–9.1 (`/evil.com` on 8.4), so a normalised path is no redirect target.

### Origins: `stdin` and `env` are not local input

*Origins* makes `stdin` `user`, while the *Sanitisers* diagram and 393b treat
`gets stdin` as `channel`. Under inetd, stdin is the socket; under CGI, the
request body is on stdin and the query and headers are in `env` (reasoning).
`trusted-local` as first drafted, trusting `env` and a `user` origin that included stdin, would silence exactly those scripts.

- `stdin` is a `channel` origin, and `user` is kept for input typed into Tk (`-validatecommand`, `entry`, `tk_getOpenFile`).
- `trusted-local` trusts only `argv` and `user`; `env` and `channel` stay hostile in every preset (D33).
- Reading `env(X)` or `argv` gives `env`/`argv` plus the origins of whatever the script wrote there, so a write cannot launder a value.
- `-errorinfo` and `::errorInfo` carry the origins of the words the raising command saw, as `catch`'s message does (today's analyser already draws T101 for both).

### Run-time taint

- **Duplicate before every tag write,** not only at sources: `lindex $l $i` returns the very object `lindex $l 0` and a `[list $lit]` literal hold, so tagging it in place taints a shared literal (reviewer's run via `tcl::unsupported::representation` on 8.6 and 9.1).
- **Tags cross interpreters by interning.** A `u32` index into one interpreter's fact table means something else in a child's; a value crossing `interp alias` or `interp eval` is re-interned (reasoning).
- **`enforce` decides decidable colours at the sink.** The VM does not refine on branches, so `if {[string is digit -strict $x]} {exec sleep $x}` would raise under `enforce` while the analyser is quiet. At a sink the VM tests the decidable `-safe` colours (`crlf-free`, the lead colours, `shell-atom`, `numeric`) on the actual string before reporting, which is also the oracle of *Following the proof* item 5; the fuzzer lane counts a report as a false negative only after that test.

## Proposed steps

- **393a. Colour table.** `CoreColour`, `TaintColourId`, `ColourSet` and `TaintTable` in `tcl-registry`; the `colour` form with `implies` and `concat`. Done when `rg 'TaintBasis|TAINT_BITS|flag_labels' rust` is empty, the compiler has no `bitflags!` for colours, and `colour sql.bound` loads from a pack.
- **393b. Sink kinds.** `CoreSinkKind`, `SinkRow` and the `sink` form; every `taint_*sink*` field becomes a row. Done when `sink_colour_mitigated`, `T102_SAFE`, `CRLF_SAFE` and `REDIRECT_SAFE` are gone and the T/IRULE corpus reports the same set, and item 244a's rows are conformance rows of 465 and 466, green under `tcl8.6`, `tcl9.0` and `tcl9.1`: `set x [gets stdin]; eval $x` draws T100, and so do the same source with `read stdin`, `chan gets stdin` and `exec cat` as the source; `argv` keeps T100; the integration design's `save` example draws T101 under all three. 244a is marked "verified by 466" (deep review W12): its fix lands on the 465 colour table, not on the `TaintBasis` path 465 deletes.
- **393c. Origins and secrets.** Split `TAINTED` into origins; `secret`, `header-class` and T108. Done when example 6 reports T108, and W310 reads `-secret` rows instead of `credential_options`.
- **393d. Spelling and parity.** The 3.0 forms, the 2.x shim and 332's round-trip for `TaintRow`. Done when every shipped spec round-trips and `body_statements.rs` has no `taint_` field arm.
- **393e. Validators.** `refines`, `-adds-from-pattern`, `-switches`, and refinement at `Terminator::Branch` for the call, `!call`, and decomposed `&&`/`||` shapes. Done when `if {[string is digit -strict $x]} { exec sleep $x }` and the anchored `regexp` guard draw no T100, and worked example 7's `integer`, `-line`, `||` and `subst` cases still draw it.
- **393f. Summaries.** Gen/kill `ProcTaintSummary` computed in one walk, with per-sink transfers, and pack-declared transfers. Done when example 4 draws no T101, and the explorer's taint view lists each proc's summary.
- **393g. Gates.** `-sink … -when` with `SinkWhen`; delete `taint_sink_gate`. Done when `TaintSinkGate` is gone from `pack_hooks.rs` and example 3 draws T100.
- **393h. Optimiser barrier.** A test that compares sink facts before and after every rewrite over the taint corpus. Done when it runs in `make test` and passes.
- **393i. Package and F5 sinks.** 390d's `-sink sql`, 360's field origins, 391's channel-read origins. Done when example 2 with a real `sqlite3` spec draws T107, and `rg 'IRULES_TAINT_SOURCE_PREFIXES|TAINTED_REFS' rust` is empty.
- **393j. Consumers.** Hover names, the sanitiser code action, MCP view and Spec Studio forms. Done when hover on example 1's `$arg` reads `tainted (argv)` and the T107 action rewrites to `:x`.
- **393k. Shape.** The `shape` must-set beside `colours`, literal classifiers for the core colours, and evaluation over SSA reaching definitions (*Following the proof*, 2–4). Done when the issue-2555 script and `open "/tmp/[pid]"` draw no W103; `set p [file normalize x]; while 1 { open $p; set p [gets stdin] }` draws T100 (the loop's phi joins the `gets` value, and the tainted code takes precedence over W103); and the corpus asserts that origins non-empty implies `shape ⊆ colours`.
- **393l. Lead colours and transfers.** The `non-empty` colour and `concat any`; `concat lead` in place of `first`; `non-pipe-prefixed`; `result -keeps C -from WORDS`; `file join`'s and `file normalize`'s rows, each citing its evidence. Done when `open "/tmp/[pid]"` draws no W103, `"[file normalize $a]$b"` with an unknown `b` still draws it, and `set x [gets stdin]; open [file join [file normalize $x] y]` draws neither T100 nor W103.
- **393m. Pipeline sink and advisory twins.** `sink pipeline`; `open`'s `fileName` as `-sink pipeline -sink path`; `path` without `path-normalised` in `-safe`; `-advisory CODE` and the once-per-word emitter for W103, W300 and W304. Done when `open [list $x]` with a tainted `x` draws T100, and every tainted `open`, `source` and option word draws exactly one finding per sink.
- **393n. Trust sets.** The hostile-origin set, the `default`, `trusted-local` and `strict` presets, the setting, CLI flag and file pragma (D33). Done when the issue-2555 script under `trusted-local` draws nothing, and under `default` draws only W313 at `file mkdir`.
- **393o. Callback and command sinks.** Sinks derived from the callback-surface inventory, with `callback-inventory --check` refusing a surface with no sink row; the `command` and `command-prefix` sinks and the `enumerated` colour with its validators; `list-canonical` checked with its head; `concat list`; expanded words at sinks. Done when *Bugs* 19–24 report as this design says, `eval [list $c evil.tcl]` draws T100, and `eval puts [list $x]` and `eval "puts [list $x]"` draw nothing.
- **393p. Numeric results.** The `numeric` and `non-negative` colours in place of `result -clean`, `is_sanitiser`'s default as `-adds numeric`, and the `expr` root-operator rule. Done when *Bugs* 25 draw nothing at the `shell` sink and `exec tail [expr {int($x)}] f` draws T102.
- **393q. Refinement over values.** Refinement on SSA versions and their copies, `?:` arms, `switch -exact` and anchored `switch -regexp` arms, and `catch`'s result variable on the `-on false` arm. Done when *Bugs* 26 draw nothing and the unanchored `switch -regexp` arm of bug 21 draws T100.
- **393r. Stored origins and variable-writing forms.** `origin stored` on `table lookup` and `session lookup`; `arg VAR -writes` carries the command's `-adds`, `-keeps` and origins to the written variable (`regsub`, `scan`, `binary scan`, `gets CHAN VAR`, `regexp` match variables). Done when *Bugs* 27 and 31 report as this design says.
- **393s. The 21.1 getter answers.** `HTTP::uri` and `HTTP::path` without `path-prefixed`, the `origin-relative` colour and the anchored validator, `ip-address` with `%ID`, no `fqdn` from `SSL::sni` or `SSL::extensions`, removal of the `HTML::encode`, `htmlencode`, `html_encode`, `html_escape`, `URI::encode_component` and `URI::escape` rows, and `MappingEscapesHtml` (D36). Done when *Bugs* 28 draws IRULE3004, *Bugs* 39's encoders earn nothing and its `string map` idiom draws no IRULE3001, `HTTP::redirect $u` after `regexp {^/(?:[^/\\]|$)} $u` draws nothing, and `string match {/[!/\\]*} $u` earns nothing.
- **393t. Lists and containers.** Re-dispatch of a `list-canonical` value's elements to the named command's sinks; element 0 not `#`-led on the 8.4 facet; elements of unknown fact get origins only; weak updates for non-literal keys. Done when *Bugs* 35 and 36 report as this design says and `DICT_KEY_OVERWRITE`'s shape draws T100.
- **393u. Formatting rules.** `format` parts by conversion, `concat`'s trimming in `lead`, `string map` lead only for literal maps, `expr` `?:`. Done when each `FORMAT_*`, `CONCAT_TRIM` and `STRING_MAP_LEAD` value, built from a tainted part, keeps no `non-pipe-prefixed`.
- **393v. `exec` positions.** argv0 and post-pipe words at the `command` sink, redirection targets at `path`, `<<` as data, and pack rows for `sh -c` and kin. Done when *Bugs* 37's `exec sh -c $x` and `exec $x` draw T100 after any character-class validator.
- **393w. Sound validators.** The closed `^[CLASS]+$` grammar, pattern words as `option` sinks without `--`, refinement only of unlinked, untraced plain scalars, and `eq`/`==`/`in` literal allow-lists. Done when every `REGEXP_*` and `REGEX_LITERAL_DASH` shape refines nothing, the reviewer's alias case draws T100, and *Bugs* 37's `eq` and `in` guards draw nothing.
- **393x1. Run-time tag.** The `taint` feature, `TaintTag` on `Obj` and `ObjectAuxiliary`, copy-on-colour, and the refcount note. Done when a feature-off build is byte-identical in size to today's and the leak counters (MM-C) stay at zero with the feature on.
- **393x2. Sinks at dispatch.** `has_sink`, the `TAINT` errorclass, and `off`, `warn` and `enforce`. Done when the worked example prints as sketched.
- **393x3. Propagation.** Concat rules in the string, list and dict opcodes and in the built-in commands. Done when a test table of 40 constructs matches the analyser's facts.
- **393x4. Conformance lane.** The warn-mode run of the conformance corpus. Done when it is byte-identical to C on every test that passes with taint off.
- **393x5. Oracles.** The iRules simulator in `enforce` and a `tcl-fuzz` taint lane. Done when the fuzzer reports the `foreach` false negative from a seed.

## Corrections to other designs

- **332** (`:236`): the 15 fields are not "the same words"; they map as the migration table above, and `taint_sink_gate` moves out of the `-native` row at `:241`. `callback_taint_inputs` (`:232`) and `taint` (`:234`) map to `-callback-origin` and `taint -complete`.
- **313** (`:939`): the rule stands, but the gate is now a `-when` on a sink row with rule `SinkWhen`, not a hook family.
- **360** (`:240-243`): field origins are `origin client`, one of several origins. `sensitive_headers` becomes `header-class sensitive`, shared with core `http`.
- **390** (`:221`, `:311`): the safe forms are `:x` and also `$x` inside a braced word, because SQLite binds both. The diagnostic is T107, and the sink kind is declared by a `sink sql` row in the sqlite3 library.
- **391** (`:20`, `:315`, `:487`): `CHANNEL` leaves the colour table entirely; channel reads give an origin from the handle type.
- **392**: add `errorclass TAINT { code {SINK} -fields {kind origin} }`, and `errors -message-from` so `catch` messages carry their origins.
- **334** (`:196`): the VM-use column gains "sink rows at dispatch, taint builds only"; codegen stays at facts only.
- **`runtime/refcount-contract.md` and `memory-management.md`**: add that the taint tag is copied by duplication and never retained. (Applied, deep review E10.)
- **`runtime/child-interp.md`** section 6: values keep their tags across `interp alias` and `interp eval`. (Applied, deep review E10.)
- **`compiler/vm-tcl-9-1.md` and `compiler/bytecode-image.md`**: state that taint is not in the image and is checked at invoke in taint builds. (Applied, deep review E10.)
- **`compiler/taint-analysis.md`**: the `TaintColour flags` section describes the table, not 17 bits.
- **[SpecTcl 3 chapter 2](../spectcl-3/02-grammar.md#taint)**: `colour-row` gains `lead`, `sink-flag` and `taint-flag` gain `-advisory`, `-sink` may repeat on a word, and `result` gains `-keeps LIST -from WORDREF` (393k–393m). (Applied 1 December 2026.)
- **[SpecTcl 3 chapter 9](../spectcl-3/09-package-surfaces.md#taint)**: the fact is a triple with `shape`, and the sink row has an advisory code. (Applied 1 December 2026.)
- **[callback-surface-inventory.md](../../contracts/callback-surface-inventory.md)**: every inventory row names its sink kind, and `callback-inventory --check` refuses a projected surface with no sink row (393o).
- **The 21.1 answer** ([taint-getter-colours](../../../../evidence/bigip/questions/taint-getter-colours.md)): its "`HTML::encode` does not exist" holds although the virtual server had no HTML profile: 21.1's command table, grammar and man pages have no `HTML::encode` (D36, decided 2 December 2026).
- **`compiler/taint-analysis.md`**: the clean-identity join is right for `colours` only; origin-free checks (W103, W300, W304) read `shape`.
- **`tcl-registry/src/taint.rs:89-94`**: the exhaustiveness promise is wrong today (four copies are not matches); 393a makes it true for `CoreColour`.

## Bugs found with today's analyser

Each line runs `./target/debug/tcl diag` (or `dataflow`).

1. **Tcl 9.0 and 9.1 lose every command source.** `--dialect tcl9.1 --source 'set x [gets stdin]; eval $x'` reports nothing; 8.6 reports T100. `read`, `chan gets` and `exec` are the same; `argv` still works.
2. **A sink after a one-argument `puts` is lost.** `--source 'set x [gets stdin]
puts $x
exec sh -c $x'` reports only T101. With `puts stdout $x`, or with the lines swapped, both fire. An unrelated `set z [gets stdin]; exec sh -c $z` after it is lost too.
3. **A code sink nested in a command substitution is silent.** `--source 'set n [gets stdin]; list [exec sh -c $n]'` reports nothing; `set r [exec sh -c $n]` reports T100.
4. **`eval` and `subst` results lose taint.** `--source 'set x [gets stdin]; set y [subst $x]; puts $y'` reports only W102: no T100 and no T101. The same holds for `eval` and for `subst -nocommands -novariables`, whose backslash pass can add CR and LF.
5. **`subst -nocommands` is gated as safe.** Example 3: `$a([cmd])` runs `cmd` on 8.4–9.1 and Jim, but T100 is suppressed (`subst_.rs:272`).
6. **An unresolved `package require` silences the file.** `dataflow --source 'package require foo
set x [gets stdin]
puts $x'` reports zero tainted variables with `"complete": true`.
7. **The CRLF sanitiser is ignored inline in iRules sinks.** `--dialect f5-irules --source 'when HTTP_REQUEST { set l [HTTP::host]; HTTP::header insert X-L [string map {"\r" "" "\n" ""} $l] }'` reports IRULE3002; the two-statement form does not. `log local0. [string map …]` gives IRULE3003 the same way.
8. **A proc sanitiser is not recognised.** Example 4.
9. **`foreach` drops taint.** `--source 'set c [lindex $argv 0]; foreach s [list $c] { eval $s }'` reports only W101; `eval [lindex $l 0]` reports T100.
10. **Validators are not recognised.** `--source 'set x [gets stdin]
if {[string is digit -strict $x]} { exec sleep $x }'` reports T100 at 2:48, and so does the guard `[regexp {^[0-9]+$} $x]`. (With `integer` the T100 is right: worked example 7.)
11. **iRules getters are sources in every dialect.** `is_taint_source` discards its dialect (`taint.rs:381`), as its doc comment says (`:368-373`); 393i scopes field origins to the iRules library.

Found 1 December 2026 for *Value shape, advisory twins and trust*. Each is a `tcl diag --source` run on this tree:

12. **A literal lead does not count.** `open "/tmp/[pid]"` draws W103.
13. **The same with a tainted tail.** `set x [gets stdin]; open "/tmp/$x"` draws T100 and W103, though the value begins with `/`.
14. **`file normalize` is not a pipeline mitigation.** `set x [gets stdin]; open [file normalize $x]` draws T100 and W103, and so does `open [file join [file normalize $x] y]`.
15. **Twins double-report.** Every tainted `open` draws T100 and W103 at the same word; `source $x` draws T100 and W300.
16. **An inline normalised path loses W313.** `set x [gets stdin]; file delete -- [file normalize $x]` reports nothing, where `set p [file normalize $x]; file delete -- $p` draws W313. `file delete -- [file join /safe $x]` is silent too, and `file join /safe /etc/passwd` is `/etc/passwd`. This is bug 3's class: the sink operand is a command substitution.
17. **Option checks ignore the normalised lead.** `set x [gets stdin]; file delete [file normalize $x]` draws T102 and W304; the result begins with `/` or is empty (D34).
18. **The issue's script.** W103 at `open`, as quoted in *Value shape, advisory twins and trust*.

Re-run 1 December 2026 on `960bb90f`: bugs 1–11 no longer reproduce. Each
command above now reports what its bug says it should (bug 2 draws T100 and
T101; bug 5 draws T100 for `subst -nocommands`; bug 6 draws T101 after an
unresolved `package require`; bug 7's inline `string map` and bug 8's proc
sanitiser clear IRULE3002 and T101; bug 9 draws T100 through `foreach`; bug 10's
`string is digit -strict` and anchored `regexp` guards clear T100; bug 11's
`HTTP::uri` outside iRules is no longer a source). They stay listed as
regression rows for 465–470.

Found 1 December 2026 for *Code sinks, callbacks and command heads*, each a
`tcl diag` run on `960bb90f` (`--dialect tcl8.6` unless an iRules handler is
shown, which ran under `f5-irules`):

19. **Callback positions are silent.** With `set x [gets stdin]`, each of `after 100 $x`, `after idle $x`, `namespace eval ::n $x`, `namespace inscope :: $x`, `trace add variable v write $x`, `lsort -command $x {b a}`, `fileevent stdin readable $x`, `chan event stdin readable $x`, `socket -server $x 8080`, `interp create i; i eval $x`, and under `tk8.6` `bind . <Key> $x` and `button .b -command $x`, reports nothing; so does `regsub -command a abc $x` under `tcl9.1`.
20. **Definitions and transfers are silent.** `set x [gets stdin]; proc q {} $x; q`, `interp alias {} q {} {*}$x` and `proc f {x} { tailcall {*}$x }; f [gets stdin]` report nothing.
21. **`switch -glob` and `-regexp` arms lose the sink.** `set x [gets stdin]; switch -regexp -- $x {.* { eval $x }}` draws only W101, and the `-glob` form the same, where `switch -- $x {a { exec sleep $x }}` draws T100. `switch -regexp -- $x {{^[0-9]+} { exec sleep $x }}` draws nothing, though the pattern does not anchor the end.
22. **Command heads draw no taint finding.** `set c [gets stdin]; $c arg`, `{*}$c` and `[gets stdin] arg` draw only W307; `$o $m` with `m` from `gets` and `::${n}::cmd` draw nothing.
23. **The safe list idioms warn.** `set x [gets stdin]; eval puts [list $x]` draws T100 and W101, and `eval "puts [list $x]"` draws T100, W101 and W105.
24. **Expansion is silent at sinks.** `set x [gets stdin]; exec {*}$x` reports nothing.
25. **Numeric results keep full taint.** With `set x [gets stdin]`: `incr x; eval $x` draws T100; `set n [expr {int($x)}]; exec sleep $n` draws two T100s; `scan $x %d n; exec sleep $n` and `exec sleep [format %d $x]` draw T100.
26. **Refinement misses copies, `?:`, `catch` and some classes.** `set y $x; if {[string is digit -strict $x]} { exec sleep $y }` draws T100; `set y [expr {[string is digit -strict $x] ? $x : 0}]; exec sleep $y` draws two T100s; `if {[catch {expr {int($x)}} n]} {return}; exec sleep $n` draws T100; `if {[regexp {^[0-9.]+$} $x]} { exec ping $x }` draws T100 where `{^[0-9]+$}` clears it.
27. **Stored values are clean.** `when HTTP_REQUEST { set v [table lookup k]; HTTP::header insert X $v }` reports nothing.
28. **The appliance answers are not applied.** `when HTTP_REQUEST { set u [HTTP::uri]; HTTP::redirect $u }` reports only IRULE3102, though 21.1 sends `Location: //evil.example/x` for it; `HTTP::uri` keeps `PATH_PREFIXED` (`irules/http__uri.rs:108`).
29. **An inline sink operand loses the sink.** Bug 3's class is wider than nesting in `list`: `eval [HTTP::payload]` and `eval [TCP::payload]` in their data events, `HTTP::respond 200 content [HTTP::header value X]`, `HTTP::redirect "http://[HTTP::host][HTTP::uri]"`, `proc rd {} { return [gets stdin] }; eval [rd]` and a coroutine's `eval [c]` report no taint finding, while the same values through a variable draw T100, IRULE3001 or IRULE3004.
30. **Sources are missed.** `foreach {k v} [array get env] { eval $v }`, `set d [http::data $t]; eval $d` after `http::geturl`, and `proc acc {ch addr port} { eval $addr }; socket -server acc 8080` draw only W101.
31. **Variable-writing forms lose both facts.** `regsub a [gets stdin] b x; eval $x` draws only W101 (the taint is lost), and `regsub -all {[][{}()*+?.\\^$|]} $x {\\&} q; regexp -- $q abc` draws T103 (the transform is lost), where the value-returning `set q [regsub -all … $x {\\&}]` clears it. `scan` and `binary scan` keep the taint through their variables.
32. **The `while`-condition read loop loses taint.** `while {[gets stdin l] >= 0} { eval $l }` draws only W101, where `if {[gets stdin l] >= 0} { eval $l }` and a copy made in the loop and read after it draw T100. This is the idiomatic way to read a channel.
33. **TclOO flows are missed.** `oo::class create C { method m {s} { eval $s } }; set o [C new]; $o m [gets stdin]` and an instance variable set from `gets` in the constructor and `eval`ed in a method draw only W101.
34. **A sink inside a branch condition is unchecked.** `set cmd [lindex $argv 0]; if {[eval $cmd]} { puts x }`, the same in a `while` condition, and `if {[catch {eval $cmd} m]} {…}` draw only W101, where `catch {eval $cmd} m` as a statement draws T100. `set x [gets stdin]; if {[exec ls $x] eq ""} { puts y }` reports nothing at all. Every command substituted into an `if`, `elseif`, `while` or `for` condition is outside the sink walk, which is also why bug 32's loop and run-time worked example's `catch` lose their findings.
35. **List elements that are scripts are not checked.** `set x [gets stdin]; eval [list if 1 $x]` and `uplevel #0 [list eval $x]` report nothing.
36. **Elements inherit the container's colours.** `set x [string map {"\r" "" "\n" ""} [gets stdin]]; lassign $x a; puts $a` and `foreach e $x { puts $e }` draw no T101, where `puts [lindex $x 0]` draws it.
37. **`exec` validators are too generous and allow-lists too strict.** `if {[regexp {^[a-z]+$} $x]} { exec sh -c $x }` reports nothing and `if {[string is alnum -strict $x]} { exec $x }` draws only W304, though `sh -c` runs any alphanumeric command name; `if {$x eq "ls"} { exec $x }` and `if {$x in {ls pwd}} { exec $x }` draw T100 and T102, where `switch -- $x {ls - pwd { exec $x }}` draws only W304.
38. **A coroutine's resume value is clean.** `proc w {} { set x [yield]; exec sh -c $x }; coroutine c w; c [gets stdin]` reports nothing.
39. **Sanitisers for commands BIG-IP does not have.** (Fixed on `work` 2 December 2026: the rows are removed and `string map` earns `HTML_ESCAPED` through `MappingSanitises`.) `when HTTP_REQUEST { set h [HTTP::header value X]; set e [HTML::encode $h]; HTTP::respond 200 content $e }` draws only an IRULE1001 hint, `htmlencode` the same rule nothing, and `URI::escape` or `URI::encode_component` before `HTTP::header insert` only IRULE3102; the rows (`irules/html__encode.rs`, `htmlencode.rs`, `html_encode.rs`, `html_escape.rs`, `uri__encode_component.rs`, `uri__escape.rs`) claim `HTML_ESCAPED`/`CRLF_FREE` or `URL_ENCODED`. The working escape, `set e [string map {& &amp; < &lt; > &gt; \" &quot; ' &#39;} $h]`, draws IRULE3001.

## Review fixes (26 November 2026)

- **A7, G16.** `integer` adds no colour; `digit` and `alnum` need `-strict`; `-switches` makes validators sound per switch; refinement only for the call, `!call` and decomposed `&&`/`||`; a non-literal `subst` template drops every colour; `foreach`, `lmap` and `dict for` take the join over elements; worked example 7 is a real run.
- **A13 (C26).** Summaries are one walk over gen/kill transfers, whose join is closed; `param_sinks` carries per-sink transfers so callers check `-safe`.
- **G12.** `{string is}` refines `{arg end}` with the class at `{arg 0}`; `regexp` names `{arg exp}` and `{arg string}`.
- **G15.** Sink codes pick by dialect family (`f5-tcl`); `variable` carries its required flags and `-provider`.
- **R13.** `db eval` is a `subcommand` of the `sqlite3-db` handle.

## Review fixes (26 November 2026, deep review)

- **M2 (D-D).** `ProcTaintSummary` is keyed by `BodyUnitRef`.
- **W12.** 244a's rows (`gets`, `read`, `chan gets`, `exec` sources and `argv` under 8.6, 9.0 and 9.1; re-run today: T100 on 8.6, none on 9.0 and 9.1 except `argv`) are 465/466 conformance rows.
- **E10 (plan pass).** Rung-4 hooks run untagged until item 475; the runtime and engine corrections under *Corrections to other designs* are marked applied.

## Review fixes (1 December 2026, issue 2555)

- **Shape.** Colours over tainted contributors cannot prove an origin-free check wrong; `shape` is the must-set over every contributor, with `shape ⊆ colours` whenever the value is tainted.
- **Empty strings.** `concat lead` (the first non-empty part decides) replaces `concat first`, with a core `non-empty` colour; `file normalize ""` is `""`, so `path-normalised` does not imply `non-empty`.
- **`open`.** It is a `pipeline` and a `path` sink, not `code`: `list` does not brace `|true`, and normalising is not containment.
- **One finding per word and sink.** Advisory codes are the origin-free twins of sink codes; trust sets replace code-muting profiles.

## Review fixes (1 December 2026, probe and design review)

- **Callbacks and heads.** Sinks come from the callback-surface inventory, word 0 is a `command` sink, and `list-canonical` is safe only with a safe head (`eval [list $c evil.tcl]` sources the file).
- **Numbers keep their origins.** `-clean` is gone: `int`, `scan %d`, `string first` and `lsearch` return `-1`, an option to `tail`.
- **Refinement follows values,** through copies, `?:`, `switch` arms and `catch`.
- **The 21.1 answers apply.** `HTTP::uri` is not `path-prefixed`; the redirect sink needs `origin-relative`, earned by an anchored `regexp`, never by `string match`, whose brackets have no negation.
- **Lists, containers and formatting.** A list's elements are re-dispatched to the named command's sinks; elements of unknown fact keep origins only; `format`, `concat` and `string map` are not plain concatenation.
- **`exec` has positional sinks,** and validators accept only a closed pattern grammar, refine only unlinked untraced scalars, and include literal allow-lists.
- **Corrections to earlier sections.** The 9.1 `subst` gate was unsound for `-nocommands`; the path rows fail on 8.4's `~` and Jim's `./`; `stdin` is `channel`, and `trusted-local` trusts only `argv` and `user`.
- **Bugs 1–11 are fixed on `960bb90f`;** bugs 19–38 are new.

## Review fixes (2 December 2026, D36)

- **No built-in HTML encoder.** 21.1's TMM command table, command grammar and man pages have four `HTML::` commands and no encoder, F5's HTML page agrees, and 21.1 refuses `HTML::encode`, so its row, three empty-sourced lookalikes, and `URI::encode_component` and `URI::escape` are removed; a literal `string map` of the five characters earns `html-escaped`, which does not imply `crlf-free` (bug 39).
- **Sanitisers cite their command.** A sanitiser row needs a source for the command itself.


## Review fixes (2 December 2026, bugs 1–11 re-run)

Re-run on `b132951637` across 8.4–9.1, Jim and `f5-irules`: bugs 1–7 and 9–11 hold. Bug 8 held only on 8.5–9.1, for two reasons, both now fixed:

- **8.4 lost `string map` in every body.** The C8.4 `string` compiler sends `map` out of line, but the registry's `string map` compiler selection answered `Unknown` below 8.6. The proof that `string` is the builtin was dropped inside `if`, `proc` and `namespace eval` bodies, and `string map` there tainted its result. The selection is `Generic` below 8.6, as `string range`'s already was.
- **Jim summaries dropped unlowered returns.** A `return` the lowering cannot prove stays an invocation, and its block ends in a `Complete` terminator. On Jim this covers every `return [cmd …]`, and every `return` once a one-argument `puts` may re-enter `stdout`, because `jimsh`'s `puts` is `tclcompat.tcl`'s proc that runs `$chan puts`. Summaries read only `Return` terminators, so these procedures returned clean: `proc p {s} { return [string toupper $s] }; set y [p [gets stdin]]; eval $y` drew only W101 on Jim. `InvocationCompletionRoute::procedure_result` now says what such a completion hands the caller. Taint summaries join the taint of the retained invocation's words, and the exact-exit-value fold stops there.

**Jim keeps the stock `stdout` proof.** A fresh `jimsh` document now starts with the proof 8.4–9.1 have, so a one-argument `puts` no longer withdraws later sanitisers. It is sound only while `stdout puts …`, and `unknown` once `stdout` is gone, still run the stock code:

- **Dialect fact.** `StandardChannelDispatch` says how a default-channel write reaches stdout. `ChannelTable` (C Tcl) looks up no command. `ChannelCommand` (Jim) looks up `stdout`, then `unknown`.
- **Walk.** On Jim, a step whose command-binding transitions may name either command withdraws the proof. That covers a non-literal name, a namespace tail of `stdout` or `unknown`, `rename`, `alias` and an unknown transition. A step with no declared transitions withdraws it if it writes `CommandBindings`.
- **Registry.** Jim's `proc` lacks `BODY_RUNS_IN_OWN_FRAME`, because `&name` statics link the defining scope's variables. So `authored_source_retains_callback` counted every Jim `proc` as a retained callback, and each definition withheld the command world. A `DEFINES_PROCEDURE` body runs only when its name is called, so it no longer counts. Only Jim's `proc` has `DEFERS_BODY` and `DEFINES_PROCEDURE` without `BODY_RUNS_IN_OWN_FRAME`.
- **Jim rows.** `local`, `upcall`, `xtrace`, `ref`, `finalize`, `collect` and `ensemble` had no effect facts, so the walk read them as running nothing. Each now writes `InterpState`, which withdraws the proof.

Still open: `local proc string …` and `upcall proc string …` do not tell the walk that `string` changed, because neither row says it runs its arguments as a command. A later `string map` is still trusted as the builtin on Jim. This predates the change above.
