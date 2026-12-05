# Taint analysis — sources, sinks, colours, and interprocedural propagation

How the taint engine tracks untrusted data from its sources to dangerous
sinks, how taint colours model sanitisation, and where to add taint rules for
a command.

The taint engine tracks whether values originate from untrusted sources (user
input) and whether they reach dangerous sinks (XSS, injection, SSRF).
`TaintLattice` models the taint state of each SSA value; `TaintColour` flags
model which sanitisation properties hold.  Interprocedural propagation extends
taint tracking across procedure boundaries.

Source: `rust/tcl-compiler/src/taint.rs` — `TaintColour`, `TaintLattice`,
`propagate_taints`, `find_taint_warnings` / `find_taint_warnings_for_cu`,
`classify_network_interp_sinks`, `emit_double_encode_warnings`,
`find_destructive_file_warnings`, `find_setter_constraint_warnings`;
`rust/tcl-registry/src/taint.rs` — `TaintColour`, `SetterConstraint`,
`is_taint_source`, `taint_source_colour`, `is_sanitiser`,
`classify_taint_sinks`, `TaintSinkInfo`

### TaintLattice

`TaintLattice` is a single field: a `TaintColour` bag. The `TAINTED` bit
says "may be tainted"; every other bit is a proven mitigation.

```rust
TaintLattice::clean()                                    // no TAINTED bit set
TaintLattice::tainted()                                  // tainted, no mitigation proven
TaintLattice::tainted().with(TaintColour::URL_ENCODED)   // tainted, but URI-encoded
```

- `clean()`: literal or constant — definitely safe.
- Tainted with mitigation colours: tainted but with known safety properties.
- `tainted()`: tainted with no safety guarantees.
- Join: `TaintLattice::join` unions the taint bits (may-have) and
  intersects the mitigation colours (must-have) across operands that
  actually carry taint. A clean operand is the join identity, so it never
  dilutes the other operand's mitigations.

### TaintColour flags

`TaintColour` is a `bitflags` set over `u32`, with its atomic declarations in
the registry-owned `TaintColourAtom` enum at `rust/tcl-registry/src/taint.rs`.
Spec data (`taint_transform`,
`taint_double_encode_colour`, `taint_sink_safe_colour`) can name colours.
`rust/tcl-compiler/src/taint.rs` declares a same-width mirror. Its bridge
exhaustively matches the registry-owned `TaintColourAtom` enum in both
directions, then asserts the mapped mask is bit-identical; adding a registry
colour therefore breaks the compiler match until it is handled deliberately.

| Flag | Meaning |
|------|---------|
| `TAINTED` | May be tainted — the one non-mitigation bit |
| `CRLF_FREE` | No carriage return or linefeed characters |
| `URL_ENCODED` | URI-encoded (percent-encoding) |
| `HTML_ESCAPED` | HTML entity-escaped |
| `LIST_CANONICAL` | Canonical Tcl list representation |
| `SHELL_ATOM` | Safe as a single shell word |
| `REGEX_LITERAL` | Regex-quoted literal |
| `PATH_PREFIXED` / `PATH_NORMALISED` / `PATH_BOUNDED` | Path-shape mitigations |
| `NON_DASH_PREFIXED` | Cannot be read as an option flag |
| `HEADER_TOKEN_SAFE` | Safe as an HTTP header token |
| `IP_ADDRESS` / `PORT` / `FQDN` | Validated network-address shapes |
| `PATH_JOINED` | Assembled by `[file join]` (portable, not canonicalised) |
| `CHANNEL` | A channel handle |

Colours compose with `|` (bitwise OR); mitigations join by `&`
(intersection).

Named masks on the compiler's `TaintColour`: `ALL` (every mirrored bit),
`T102_SAFE` (`PATH_PREFIXED | NON_DASH_PREFIXED | IP_ADDRESS | PORT | FQDN`),
`CRLF_SAFE` (`CRLF_FREE | IP_ADDRESS | PORT | FQDN`), and `REDIRECT_SAFE`
(`PATH_PREFIXED | PATH_NORMALISED`).

### Source and sink classification

**Sources** — `tcl_registry::taint::is_taint_source` accepts four kinds of
evidence, all registry data:

- `Traits::TAINT_SOURCE` on the `CommandSpec` (`gets`, `read`, `exec`,
  `socket`);
- `Traits::UNNORMALISED_HTTP_GETTER` on the `CommandSpec` (`HTTP::uri`,
  `HTTP::path`, `HTTP::query`);
- `Traits::TAINT_SOURCE` on a resolved `SubCommand` (`chan gets`,
  `chan read`, `encoding convertfrom`) — resolved prefix-aware, so an
  abbreviation cannot dodge it;
- the registry's taint-source index (`CommandRegistry::taint_source`), which
  holds the iRules namespace getters (`HTTP::header`, `HTTP::cookie`,
  `IP::client_addr`, …) with each spec's own `taint_source` colour. The index
  is global, so an entry counts only where its spec is visible: under the
  queried dialect, or in the registry's own surface when none is given.

`taint_source_colour` returns the colour the source stamps, augmented with
derived safety properties.

**Sinks**: classified by `tcl_registry::taint::classify_taint_sinks`, which
returns a `TaintSinkInfo` built from the spec's declared sink fields —
`taint_output_sink` (narrowed by `taint_output_sink_subcommands`),
`taint_log_sink`, `taint_network_sink_args`, and
`taint_interp_eval_subcommands` — plus a trait-driven `is_code_sink` from
`Traits::TAINT_SINK | Traits::EVALUATES_CODE`. The most specific fact wins: a
command with a declared sink code uses that code, and only a command with no
declared code falls back to the T100 code-execution classification.

- Code execution: `eval`, `exec`, `uplevel`, `subst`, unbraced `expr` → T100
- Output: `puts` (`taint_output_sink = "T101"`) → T101
- HTTP response body: `HTTP::respond` → IRULE3001 (XSS)
- Headers/cookies: `HTTP::header` / `HTTP::cookie` insert/replace forms →
  IRULE3002 (injection)
- Log output: `log` (`taint_log_sink = "IRULE3003"`) → IRULE3003 (log injection)
- Redirect: `HTTP::redirect` → IRULE3004 (open redirect)
- Network address: any spec with `taint_network_sink_args`, at exactly the
  positional slots it names → T104 (SSRF)
- Cross-interpreter eval: `taint_interp_eval_subcommands` → T105

`classify_taint_sinks` is called with an empty dialect set from the compiler
side, so a sink the active profile bans (`exec` under `f5-irules`) keeps its
classification if it appears in source anyway.

### Taint transforms

For source-backed substitution, taint analysis first retains a
`NormalTaintInvocation` under the actual registry metadata and reads its
transform projection. A legacy `transform_colour` registry lookup is used
only on the explicit nominal-metadata compatibility path when no source tokens
are available. A command's spelling alone therefore does not grant a
source-backed sanitizer classification. The transform colour is taken from
the resolved operation (including a selected subcommand when present):

- `URI::encode` on tainted data: adds `URL_ENCODED | CRLF_FREE`.
- `string map` with a braced literal mapping adds each colour the mapping
  proves (`TaintTransformCondition::MappingSanitises`): `CRLF_FREE` when it
  deletes CR and LF, `HTML_ESCAPED` when it escapes `& < > " '`. BIG-IP has no
  `HTML::encode`, `URI::escape` or `URI::encode_component` (design 393, D36).
- `file normalize` adds `PATH_NORMALISED`; `file join` adds `PATH_JOINED`.

A command with *no* registry classification at all — not a source, sanitiser,
transform, or passthrough — is not a no-op: `TaintLattice::shape_unproven`
keeps the `TAINTED` bit but strips the `T102_SAFE` shape colours, because an
arbitrary transformation (`string tolower`, `lindex [split …]`) cannot be
assumed to preserve a "cannot start with `-`" proof.

### Validators

A command whose true result proves something about one of its arguments
declares `CommandSpec::taint_validator`: given the call's argument words, the
argument it validates and the colours it proves. `string is digit|alnum
-strict` and `regexp ?-nocase? {^[CLASS]+$} string` (a class of letters,
digits and underscores) prove `SHELL_ATOM | CRLF_FREE | NON_DASH_PREFIXED`;
`string is integer` proves nothing, since it accepts `-5`, ` 5` and `"5\n"`.
The sink pass (`sink_warnings/validators.rs`) keeps a warning only when no
dominating block entered by a branch's true edge tests the same SSA version
of its variable with a validator, alone or as a conjunct of `&&`. `||`, `!`
and any other condition shape prove nothing.

### A withdrawn command world

An opaque step (a dynamic `eval` or `subst`, an unresolved `package
require`, a loop back edge over one) withdraws the command-binding world, so
later dispatches have no proved target. Lowering and the must-proof
diagnostics keep treating them as unknown. Taint is a may-analysis, so a
dispatch whose binding is unknown for that reason carries
`SourceInvocationBinding::withdrawn_world_head`, the head it named, as
advice: the registry command of that name is a possible sink unless the
module defines a command by it. Such a sink reads an operand as the join of
every version of the variable and of every withdrawn-world write of it
(`definition_taint::withdrawn_world_writes`); with neither it reads clean.

### Interprocedural taint propagation

`solve_interprocedural_taints`
(`rust/tcl-compiler/src/taint_interproc.rs`) extends taint tracking across
procedure boundaries using `ProcTaintSummary` values:
1. Analyse each procedure in isolation.
2. For each call site, propagate caller taints into callee parameters.
3. Propagate callee return taint back to the caller's result variable.
4. Iterate until fixpoint.

#### Parameter starting taint

A value is clean when it is static. A parameter's starting taint is the join
of what every call site the solve sees passes it: clean when each passes a
literal or a value already proven clean, tainted (with the join's
mitigations) when one passes a tainted or unknown value. A parameter with no
seen caller starts clean, so a library procedure called only from another
file does not warn on its own. A call the solve cannot resolve is not a
seen call site: after `eval` of tainted text, which may redefine any
procedure, a later `aaa [gets stdin]` does not seed `aaa`. A default is clean: `proc` stores it as a
literal word and Tcl never substitutes it (`proc f {{x {[clock seconds]}}}
{return $x}` returns the text `[clock seconds]` on tclsh 8.4–9.1).

`seed_entry_taints` is the one owner of these starting values: it writes an
explicit version-0 entry for every formal, clean or not. Propagation reads an
absent version as clean (the fixpoint's bottom); the positioned sink readers
read an absent version as unknown. With every formal seeded, the two agree on
parameters. An absent version-0 entry is then an incoming non-local value
(a global or namespace variable, a linked caller variable) that no seed
describes.

A literal store is static too: after `catch {set x 1}`, `$x` is clean. Two
literal stores are not yet seen as static, because the read after them has no
represented version and stays unknown: a store inside a substituted `catch`
(`set code [catch {set x 1} rc]`), which leaves `x` only maybe defined and its
contents written by nested evaluation, and `uplevel 0 {set x 1}`, which widens
the variable context.

Source-backed interprocedural option-write summaries use the selected original
call owner. The compiler first reborrows a registered-instance write schema,
then the ordinary selected command write schema, and carries each selected
Global operand through its original written-name receipt. If a supplied source
owner or target is unavailable, the summary keeps the existing global
definitions conservatively. The source-backed CFG uses the retained Module's
actual `LexerConfig`; a Registry profile does not replace that per-source
configuration. Raw command spelling lookup is retained only for explicit
ownerless standalone inputs. These summary names do not establish a
physical variable cell or a completed runtime write. Source formal topology is
retained separately for Native and Logical declarations; absent declaration
ownership produces an unknown source summary rather than an empty signature.
`Module::original_source_formal_topology` is consumed by `infer_proc_summary`
and by `converge_summaries_with`, whose repeated inference path uses the same
source-aware summary builder. The source topology contains ordered syntax
formal facts only; method, lambda and installed-only bodies retain separate
owners and are not inferred from this procedure topology.

#### What a summary costs, and why

A summary is a **transfer function**, not a single value: a clean base return
taint, plus — for each parameter — one return taint per colour basis, so a
caller can ask "what comes back if I pass a value tainted *this* way?".  There
are 17 bases, so inferring a summary the direct way is `1 + 17P` complete
dataflow solves over the procedure's control-flow graph, for `P` parameters.
That is the dominant cost of the whole pass: about 80% of `run_all_checks` on
tcllib's `practcl.tcl`.

Two prunes cut it down.  Both are **proofs that a solve would return a value
already in hand**, not approximations, so summaries stay bit-identical — which
is what lets the debug fixpoint guard and the `compiler_check` corpus
differential keep validating the inference unchanged:

- **Constant return** — `collect_return_taint` reads the taint map only through
  `var_taint`, reachable only from `word_taint`'s three substitution branches, and
  all three require the return word to contain a `$` or a `[`.  A procedure whose
  executable returns are all value-less or all substitution-free therefore
  returns `clean` whatever the map holds, so the whole summary is the clean one:
  **0** solves instead of `1 + 17P`.  This is the common case in real Tcl — a
  procedure that returns nothing, a literal, or a braced constant.
- **Unread parameter** — `seed_entry_taints` skips a name that is not interned in
  the SSA, so seeding a parameter the body never reads leaves the initial taint
  map bit-identical to the clean base run's.  The scenario *is* `return_base`:
  **0** solves instead of 17, per such parameter.

What remains is `1 + 17 × (parameters actually read, in a procedure whose return
value is substitution-bearing)`.  Collapsing that last `17×` needs a different
representation — one multi-colour symbolic traversal carrying a
per-`(parameter, basis)` dependency bitset — which changes what the solver
computes rather than skipping work it can prove redundant, and is not attempted.
`cargo run --release -p tcl-lsp-db-it --example tail_profile` measures the phase.

#### Original source formal topology

Interprocedural taint summaries use `Module::original_source_formal_topology`
for the exact Module-owned `ProcedureId`. The issuer reborrows the retained
original declaration and selected formal-list owner before attaching topology
to `ProcTaintSummary.source_formals`. `SourceProcedureFormalTopology::Native`
retains the original Native `ParamList` protocol and selected parameter
grammar. `Logical` retains the authored source Logical formal objects and
mapped source name fields. Both retain required/default/rest order and expose
an argument-count shape; summary binding uses that shape and the selected
source topology instead of reconstructing formals from the compatibility
`Procedure.params` labels.

This is readonly declaration syntax for source analysis. It does not establish
that a procedure was installed, called, entered, completed, or assigned frame
slots or current local cells. Missing or ambiguous declaration ownership,
source correspondence, selected grammar, or formal syntax leaves source
formals unavailable and the production summary unknown. Native byte formals,
including Jim's separately selected binding grammar, remain distinct from
Logical Unicode source formals. This contract does not assert a BIG-IP
provider-specific result.

The owner path is `Module` body ID → retained declaration/formal topology →
`ProcTaintSummary.source_formals` → source arity and argument transfer in
`taint_interproc.rs`. The fixed selector
`source_summary_reborrows_formals_from_its_actual_module_body` covers a
Logical defaulted formal and rest formal, plus refusal after the compatibility
parameter vector is changed. It is source coverage; no runtime execution is
claimed.

### Convergence

`converge_summaries_with` drives the summary fixpoint from a dirty set: a
procedure is re-inferred only when one of its callees' summaries moved.  The
reverse call graph comes from two sources unioned — the declared
`InterproceduralAnalysis::direct_calls`, plus `resolved_callees`, which scans the
very CFG statements the inference resolves calls from and so supplies the edges
`direct_calls` drops for a callee reached through a command substitution
(`symbolNodeOf` in `set n [$t get [symbolNodeOf …] …]`, a self-call inside
`[expr {[fib …]}]`).

A missed edge is still not a wrong answer: the worklist is followed by an
unconditional round-robin completion sweep that re-queues any procedure whose
summary still moves, and the lattice is monotone over a finite domain, so the
true least fixpoint is always reached.  **The sweep is deliberately retained.**
Removing it would require *proving* the dependency graph complete, and neither
source is: `direct_calls` misses nested substitutions, and `resolved_callees`
scans CFG statements rather than the raw words `word_taint` recurses into.  An
under-converged fixpoint is a taint **false negative** — a silently missed
security diagnostic — a much worse failure than one extra `O(F)` sweep when
the prunes above make each inference cheap.

### Worked example — `HTTP::header value Host` → `HTTP::respond`

```tcl
set host [HTTP::header value Host]
set lower [string tolower $host]
HTTP::respond 200 content "<h1>$lower</h1>"
```

1. `HTTP::header` is a taint source (registry taint-source index) → `host`
   carries `TAINTED` with its declared source colour.
2. `string tolower $host` carries no registry taint classification, so the
   taint survives and `shape_unproven` strips the `T102_SAFE` shape colours →
   `lower` is still tainted.
3. `HTTP::respond` declares `taint_output_sink = "IRULE3001"` → `IRULE3001`
   ("Tainted data in HTTP response body").

### Diagnostic codes

Every code below is a `DiagCode` variant in
`rust/tcl-core-types/src/diag_code.rs`; the iRules ones are spelled
`DiagCode::Irule3001` in Rust and `"IRULE3001"` in their string form.

| Code | Category |
|------|----------|
| T100 | Dangerous code-execution sink (`eval` / `uplevel` / `subst` / unbraced `expr` / `exec`; also braced-`expr` operands for type coercion) |
| T101 | Tainted output (`puts`) |
| T102 | Option injection (tainted arg without `--`) |
| T103 | Regex injection / ReDoS (internal) |
| T104 | SSRF (network address sink) |
| T105 | Cross-interpreter code injection (`interp eval` / `invokehidden`) |
| T106 | Double-encoding (internal) |
| IRULE1007 | Collection without its registered release on the same connection side |
| IRULE1008 | `*::release` without a matching `*::collect` on the same connection side |
| IRULE3001 | Tainted data in HTTP response body |
| IRULE3002 | Header/cookie injection |
| IRULE3003 | Log injection |
| IRULE3004 | Open redirect (`HTTP::redirect`) |

## Decision rule

- To add taint tracking for a new command: set `taint_source: Some(colour)`
  on its `CommandSpec` for sources, or set the relevant `taint_*_sink*`
  fields (read by `classify_taint_sinks`) for sinks.
- To add a new sanitiser: declare `taint_transform: Some(colour)` on the
  command spec and ensure source-backed analysis can retain the selected
  `NormalTaintInvocation`; the nominal fallback is restricted to its explicit
  detached compatibility path. A colour above bit 14 will not reach the
  compiler until its mirror gains the bit.
- Taint colours join by intersection — if any path is unsanitised, the colour
  is lost at the merge point.

## Related docs

- [Example 12 in walkthroughs](../../../docs/design/compiler/example-walkthroughs.md#example-12-taint-analysis--httpheader-to-httprespond-subcommand-flow-and-spec)
- [GLOSSARY.md — Taint analysis](../../GLOSSARY.md#taint-analysis)
- [compiler-pipeline-overview.md](compiler-pipeline-overview.md)
