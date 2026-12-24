# BIGIP-NAME-069: In a tmsh cli script and an iApp implementation, is `proc` the stock handler, which takes its body as an evaluated value (quoted, bare, computed, built with `list`), or does the host restrict the body to a braced literal as the TMM rule loader does?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-069
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

`procedure_definition_body_policy` (`rust/tcl-registry/src/native_procedure.rs`) answers `BracedLiteralEstablished` for `Family::F5Tcl`: a braced body defines the procedure and its body is analysed; any other formation is undecided, so the definition completes unknown and nothing after it in the script is proved. The measured answer replaces that row with `EvaluatedValue` or `OriginalBracedLiteral`.

## What is needed

In a tmsh cli script and an iApp implementation, is `proc` the stock handler, which takes its body as an evaluated value (quoted, bare, computed, built with `list`), or does the host restrict the body to a braced literal as the TMM rule loader does?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Ran; no stock control for this area (work order section 2.5). Lines: `braced` 0\|a; `quoted` 0\|b; `bare` 0\|; `computed` 0\|d; `built` 0\|e; `bodyof` 0\|{return b} {return d} | [check-069-cli](../../tcl/bigip-bq-check-069-cli.md) · [check-069-iapp](../../tcl/bigip-bq-check-069-iapp.md) · [check-069-icall](../../tcl/bigip-bq-check-069-icall.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Ran; no stock control for this area (work order section 2.5). Lines: `braced` 0\|a; `quoted` 0\|b; `bare` 0\|; `computed` 0\|d; `built` 0\|e; `bodyof` 0\|{return b} {return d} | [check-069-cli](../../tcl/bigip-bq-check-069-cli.md) · [check-069-iapp](../../tcl/bigip-bq-check-069-iapp.md) · [check-069-icall](../../tcl/bigip-bq-check-069-icall.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Ran; no stock control for this area (work order section 2.5). Lines: `braced` 0\|a; `quoted` 0\|b; `bare` 0\|; `computed` 0\|d; `built` 0\|e; `bodyof` 0\|{return b} {return d} | [check-069-cli](../../tcl/bigip-bq-check-069-cli.md) · [check-069-iapp](../../tcl/bigip-bq-check-069-iapp.md) · [check-069-icall](../../tcl/bigip-bq-check-069-icall.md) |

All evidence files for this question:

- [check-069-cli](../../tcl/bigip-bq-check-069-cli.md)
- [check-069-iapp](../../tcl/bigip-bq-check-069-iapp.md)
- [check-069-icall](../../tcl/bigip-bq-check-069-icall.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-069:

````markdown
#### BIGIP-NAME-069 — Which `proc` body formations define a procedure outside TMM

- **Question.** In a tmsh cli script and an iApp implementation, is `proc` the stock handler, which takes its body as an evaluated value (quoted, bare, computed, built with `list`), or does the host restrict the body to a braced literal as the TMM rule loader does?
- **Why the toolchain needs it.** `procedure_definition_body_policy` (`rust/tcl-registry/src/native_procedure.rs`) answers `BracedLiteralEstablished` for `Family::F5Tcl`: a braced body defines the procedure and its body is analysed; any other formation is undecided, so the definition completes unknown and nothing after it in the script is proved. The measured answer replaces that row with `EvaluatedValue` or `OriginalBracedLiteral`.
- **Environments.** tmsh cli script (shown); iApp implementation and iCall with the §2 wrappers, using `uplevel #0 $bnc_s`.
- **Already on record.** Not measured. `info patchlevel` is 8.4.6 in all three contexts on 21.1.0.1.

```tcl
cli script /Common/bnc_c69 {
proc script::run {} {
    set bnc_id BIGIP-NAME-069
    set bnc_obs {
        braced   {proc ::bnq69a {} {return a}; ::bnq69a}
        quoted   {proc ::bnq69b {} "return b"; ::bnq69b}
        bare     {proc ::bnq69c {} list; ::bnq69c}
        computed {set bnq69body {return d}; proc ::bnq69d {} $bnq69body; ::bnq69d}
        built    {proc ::bnq69e {} [list return e]; ::bnq69e}
        bodyof   {list [info body ::bnq69b] [info body ::bnq69d]}
        clean    {foreach c [info commands ::bnq69*] {rename $c {}}; catch {unset ::bnq69body}; list}
    }
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        puts "BNC|$bnc_id|cli|$bnc_l|$bnc_rc|$bnc_r"
    }
}
}
```

| Label | Tcl 8.4 (`rc`, result) | Basis | Tcl 8.6 / 9.0 |
|---|---|---|---|
| `braced` | `0` `a` | tclsh 8.4.20 | same |
| `quoted` | `0` `b` | tclsh 8.4.20 | same |
| `bare` | `0`, empty | tclsh 8.4.20 | same |
| `computed` | `0` `d` | tclsh 8.4.20 | same |
| `built` | `0` `e` | tclsh 8.4.20 | same |
| `bodyof` | `0` `{return b} {return d}` | tclsh 8.4.20 | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |

## 5. Recording results

### What to send back

One fenced block per check and environment, in this form. Keep the `BNC|…`
lines exactly as printed (all TMMs, duplicates removed).

````text
CHECK: BIGIP-NAME-012
BUILD: BIG-IP 21.1.0.1 build 0.0.26 Point Release 1   (from tmsh show sys version)
PLATFORM: <tmsh show sys hardware platform>, 4 TMMs
ENVIRONMENT: TMM RULE_INIT, unattached rule /Common/bnc_r12
TCL: info patchlevel 8.4.6   (from BIGIP-NAME-001 in this environment)
DATE: 2026-11-20
SNIPPET: as written   (or: the exact text that ran, if anything was changed, and why)
LOAD: ACCEPT          (or the loader's message)
OUTPUT:
BNC|BIGIP-NAME-012|tmm0|def|0|
BNC|BIGIP-NAME-012|tmm0|mk|0|::bnq12::a
…
CONTROL (optional): the same lines from /usr/bin/tclsh8.4, with its info patchlevel
VERDICT: matches 8.4   (or: differs: <labels>; command unavailable: <message>; recorded)
NOTES: anything that did not go to plan (missing lines, cleanup that failed, objects left behind)
````

Rules for the report:

- Report what ran. If a snippet had to be changed, send the changed text.
- Keep load rejection separate from run-time results. A rejected rule has a
  `LOAD:` message and no `OUTPUT:`.
- Do not fill in a line that did not appear, and do not carry a result from
  one environment or build to another.
- An unavailable context or command is a result; say how you know.
- Send the BIGIP-NAME-001 block for each environment and build once.

### Where results are filed

The repository's evidence standard is
`docs/design/contracts/tcl-execution-evidence.md`: evidence is a script that
actually ran, the environment it ran in, the question it answers and the
measured result. The returned blocks map onto it directly.

1. The returned blocks are filed unchanged under
   `experiments/name-handling/f5/`, one file per appliance build and
   environment.
2. Each check whose result the code will rely on becomes one file under
   `evidence/tcl/`, named `bigip-name-<NNN>-<environment>.md`, using
   `experiments/name-handling/f5/ANSWER-TEMPLATE.md`: **Question** (the check's
   question and why), **Assumptions** (build, environment, anything changed),
   **Script** (the exact snippet), **Results** (one subsection per environment
   with the `BNC|…` lines). `make check-tcl-evidence` checks the format.
3. Fill in the check's row in this document (observed result, build,
   environment, date, verdict).

### Who updates the code when a check differs from 8.4

| Area | Rust owner to update | Test data to extend |
|---|---|---|
| Naming recipe selection for F5 | `NativeNameProtocol::for_point` (`rust/tcl-syntax/src/naming/native.rs`); `ObservedBigIpNamePolicy` and `MeasuredBigIpNameScope` (`rust/tcl-syntax/src/naming/execution_policy.rs`); `observed_name_policy` (`rust/tcl-registry/src/f5/naming.rs`); `VendorSourceNamePolicy` (`rust/tcl-syntax/src/naming/vendor_source.rs`) | a measured scope per build, context and event |
| Command name resolution | `resolve_command_with`, `command_resolution_candidates`, `written_command_parts` (`rust/tcl-syntax/src/naming.rs`); `rename_*`, `alias_*` methods of `NativeNameProtocol` | `rust/tcl-syntax/tests/data/command_resolution_vectors.txt` |
| Namespaces | `namespace_address_input`, `namespace_tail_bytes`, `namespace_qualifier_bytes`, `report_native_namespace_operation_error` (`rust/tcl-syntax/src/naming/native.rs`) | `rust/tcl-syntax/tests/data/namespace_op_vectors.txt` |
| Variables and array elements | `variable_root_input`, `combined_variable_input`, `separate_variable_input` (`rust/tcl-syntax/src/naming/native.rs`); `rust/tcl-syntax/src/naming/variable_geometry.rs`, `variable_spelling.rs`, `compiled_variables.rs` | `rust/tcl-syntax/tests/data/variable_resolution_vectors.txt` |
| `$` substitution | `GRAMMAR_F5_TCL` (`rust/tcl-dialect/src/model/family.rs`); `VarSyntax`, `BracedVarStyle`, `ArrayIndexSyntax` (`rust/tcl-dialect/src/grammar.rs`); `scan_var_ref` (`rust/tcl-lexer/src/word_parts.rs`) | lexer tests in `rust/tcl-lexer` |
| Procedure naming | `command_publication_input`, `command_publication_slot` (`rust/tcl-syntax/src/naming/native.rs`); `FormalParameterError` (`rust/tcl-syntax/src/formal_params.rs`) | `rust/tcl-syntax/tests/data/native_procedure_name/` |
| iRules in TMM | `rust/tcl-registry/src/commands/irules/call.rs`; `ProtocolNamespaceSpec` (`rust/tcl-registry/src/profiles.rs`); `Family::closed_load_time_resolution` (`rust/tcl-dialect/src/model/family.rs`); `AuthoredTmmStaticPolicy` (`rust/tcl-runtime-api/src/authored_tmm.rs`), `rust/tcl-vm/src/interp/authored_tmm_static.rs`; `docs/design/contracts/namespace-model.md` | `rust/tcl-irule-test` scenarios |
| tmsh, iApp, iCall | `BigIpExecutionContext` (`rust/tcl-dialect/src/model/bigip_execution_context.rs`); `rust/tcl-registry/src/commands/iapps/`; `apl_name_to_tcl_var` (`bigip-conf-rs/crates/bigip-conf/src/apl/variable_names.rs`) | iApp diagnostics tests in `bigip-conf-tree-rs/crates/bigip-conf-tree` |

A `differs` verdict does not change code by itself. It becomes an
`evidence/tcl/` file first; the owner then adds the F5 rule with that file as
its citation and a regression that reads the recorded lines.

## 6. Open questions that need a human

1. **Which 8.4 is the baseline?** The vectors are pinned on 8.4.20, the
   on-box control is 8.4.13 and the embedded Tcl is 8.4.6. Re-importing an
   already imported command (BIGIP-NAME-024) may be one place where they
   differ. Should "matches 8.4" mean 8.4.6 where the patch levels disagree?
2. **Which BIG-IP releases must be covered**, and is one result per release
   enough or is it needed per build? Everything on record is 21.1.0.1.
3. **May the destructive check run?** BIGIP-NAME-055 renames a built-in iRules
   command and renames it back. It needs explicit permission and a disposable
   unit.
4. **Relative `proc` placement in tmsh, iApp and iCall** is measured and is not
   Tcl 8.4. Should those contexts get their own rule now, or wait for a second
   release?
5. **The TMM `namespace eval … set` result** (BIGIP-NAME-051) contradicts 8.4
   and has no explanation yet. Does it block using the 8.4 variable recipe for
   iRules?
6. **Rule procs and Tcl namespaces.** `docs/design/contracts/namespace-model.md`
   §3 says a proc in rule `my_irule` becomes `::my_irule::my_helper`; the
   measurements say the proc runs in `::` and is invisible to
   `namespace which`. Which statement should the code follow until
   BIGIP-NAME-045 is run?
7. **APL Tcl callbacks.** `BigIpExecutionContext::IAppPresentationTclCallback`
   is documented as never measured, yet `evidence/tcl/bigip-apl-*.md` records
   about 150 callback executions on 21.1.0.1. Is that context now in scope?
   Parser review follow-up, pending device evidence: capture the exported APL source,
   import outcome and selected field/callback result with an optional expression containing
   `[list {]} yes]`. The braced first element contains a literal closing bracket.
   Compare a simple bracketed expression in the same context. Record TMOS version and
   original source range. Prior callback measurements do not answer this boundary case.

   Separate config-reader probe: in a disposable config, observe load, save and block
   identity for a quoted object name containing an opening brace followed by a sibling
   stanza. Also compare an iRule stanza containing a Tcl bare word with an interior
   quote (`set x a"`) with the equivalent braced word. Record tmsh's file boundary
   and, where accepted, the executed event value separately. The native editor and
   tree-sitter readers disagree on boundaries; the appliance result is pending.
8. **Filing.** This document files returned blocks under
   `experiments/name-handling/f5/` and converted evidence under
   `evidence/tcl/`. Confirm that split, or name the single place wanted.
9. **`HTTP::header NAME VALUE` after a response** is now check
   BIGIP-NAME-068. Until it is run,
   `irules_checks::tests::irule1201_http_after_respond_fires` keeps its
   expectation and stays failing.
10. **Wide shift in an iRule expression.** Not a naming question, filed here
    because the constant folder now answers it from the 8.4 rule: under
    `f5-irules`, `expr {1 << 70}` folds to 0, `expr {(1 << 70) == 0}` to 1 and
    `expr {-(1 << 70)}` to 0, which is what tclsh 8.4.20 prints
    (`tcl_expr_eval::tests::the_old_folder_stays_within_the_targets_tower`).
    Run `when RULE_INIT { log local0. "[expr {1 << 70}] [expr {(1 << 70) == 0}] [expr {-(1 << 70)}]" }`
    on TMM; anything other than `0 1 0` means the F5 profile needs its own
    arithmetic model.
11. **String character model** (issue #2151). Not a naming question; filed
    here so it is measured on the same visit. `Family::F5Tcl` and
    `Family::F5Irules` answer `StringCharacterModel::Utf16CodeUnits`
    (`character_model`, `rust/tcl-dialect/src/model/family.rs`), an
    inference with no measurement behind it. Run in both TMM and a tmsh cli
    script:
    `set s [encoding convertfrom utf-8 "\xF0\x9F\x98\x80"]; puts "[string length $s] [scan [string index $s 0] %c]"`
    (in TMM, `log local0.` the same string from `RULE_INIT`). Do not put a
    hex digit after the last `\x80`: in 8.4 `\x` consumes every following hex
    digit. `4 240` means `BmpCharsElseUtf8Bytes`, as stock 8.4.20 prints;
    `2 55357` means `Utf16CodeUnits`, the current value; `1 128512` means
    neither. Record the result and the build; the arm then cites it like its
    neighbours in `canonical_builds_resolve_measured_capabilities`.
12. **Prefix operator before an iRules comparison** (issue #2165). Not a
    naming question. The compiler groups `! A contains B` as
    `(! A) contains B` (`UNARY_BP` in `rust/tcl-syntax/src/expr/parser.rs`
    against the F5 comparison rows in `rust/tcl-dialect/src/model/expr_grammar.rs`);
    `rust/tcl-irule-test/tcl/expr_ops.tcl` groups it as `! (A contains B)`.
    Run in TMM `RULE_INIT`:
    `log local0. "[catch {expr {! "abc" contains "z"}} r1] $r1 | [catch {expr {not 1 starts_with ""}} r2] $r2"`.
    If TMM groups the comparison tighter than the prefix operator, `UNARY_BP`
    is wrong for F5's custom comparisons and the compiler needs the fix; the
    harness's refusal of `not` (`_refuse_unmeasured_prefix_grouping`) can
    then be replaced by that grouping.
13. **Constant integer expressions.** The optimiser folds a constant
    expression in an F5 unit (iRule, iApp implementation, tmsh script) by the
    8.4 rule: `expr {1 + 2}` is 3 and `expr {010 + 1}` is 9 (a leading zero
    reads as octal). Run
    `log local0. "[expr {1 + 2}] [expr {010 + 1}] [expr {-010}]"` in each of
    TMM, tmsh and an iApp implementation; anything other than `3 9 -8` means
    the fold must stop for that host
    (`optimiser_coverage::an_f5_unit_folds_a_constant_expression_as_tcl_8_4_does`).
14. **Double overflow.** tclsh 8.4.20 raises `floating-point value too large
    to represent` for `expr {1e308 * 10}`, so the fold leaves it as written
    under the F5 profiles. Run `catch {expr {1e308 * 10}} r; log local0. $r`;
    if TMM prints `Inf`, the F5 profile widens like Tcl 8.5 and the fold may
    take it.
15. **Word operators on literals.** `if {"abcde" contains "cd"} {…}` in an
    iRule is folded to its body. Run
    `log local0. "[expr {"abcde" contains "cd"}] [expr {"abcde" starts_with "ab"}] [expr {"abcde" ends_with "de"}] [expr {"abc" equals "abc"}]"`
    on TMM; expected `1 1 1 1`. Also say whether tmsh and iApp Tcl accept
    these operators at all: the optimiser assumes only iRules has them.
16. **Sanitisers and getter colours the taint diagnostics trust.** Not a
    naming question. In a `when` handler the taint diagnostics (IRULE3001 to
    IRULE3004, IRULE3101, T106) stay silent when a value went through a
    command the registry marks as a sanitiser, or came from a getter whose
    result has a fixed shape (`classify_substitution_taint`,
    `rust/tcl-compiler/src/taint.rs`; the rows are in
    `rust/tcl-registry/src/commands/irules/`). None of these claims is
    measured. Run in `when HTTP_REQUEST` against a request for
    `/a%0d%0aX:%20y?q=<b>"&'%0d%0a` with the header
    `X-T: <script>"&'` and log each result with `binary scan $v H* hex`
    so control characters show:
    - `HTML::encode [HTTP::header value X-T]`: the registry claims no `<`,
      `>`, `"`, `&` and no CR or LF remain (`HTML_ESCAPED`, `CRLF_FREE`).
      Say also whether `HTML::encode` exists on the build at all.
    - `URI::encode [HTTP::query]`, `URI::encode_component [HTTP::query]` and
      `URI::escape [HTTP::query]`: claimed percent-encoded with no CR or LF
      (`URL_ENCODED`, `CRLF_FREE`).
    - `HTTP::uri` and `HTTP::path`, bare and with `-normalized`: claimed
      always to begin with `/` (`PATH_PREFIXED`). Send also a request line with an absolute URI
      (`GET http://h/x HTTP/1.1`) and one with `*` (`OPTIONS *`).
      IRULE3004 treats `PATH_PREFIXED` as a same-origin redirect target, so
      `HTTP::redirect [HTTP::uri]` is silent. Send also
      `GET //evil.example/x HTTP/1.1` and `GET /\evil.example/x HTTP/1.1`,
      log `[HTTP::uri]`, `[HTTP::path]` and `[HTTP::path -normalized]`, and
      run `HTTP::redirect [HTTP::uri]` with the response's `Location`
      captured. If TMM passes a leading `//` or `/\` through, the value is a
      protocol-relative redirect to another host and `PATH_PREFIXED` must
      stop clearing IRULE3004.
    - `IP::client_addr`, `IP::remote_addr`: claimed an address literal only
      (`IP_ADDRESS`); include an IPv6 client with a route domain (`%1`).
    - `TCP::client_port`, `TCP::remote_port`: claimed decimal digits only
      (`PORT`).
    - `SSL::sni` (in `CLIENTSSL_CLIENTHELLO`, with a client that sends the
      server name `a b\r\nc`): claimed a DNS name with no whitespace or
      control characters (`FQDN`). If TMM passes the bytes through, the
      colour has to go.
17. **A source literal read numerically after another command read it.** Not
    a naming question; the optimiser's (`expr_operand_literal_reading` in
    `rust/tcl-compiler-it/tests/it_5/optimiser_coverage/constant_folding.rs`).
    On every tclsh from 8.4.20 to 9.1.0 the numeric reading of a variable
    holding a source literal follows its string whatever read the shared
    object first, so the optimiser folds `$a` into an expression there. F5
    units stay declined until TMM answers. In `when HTTP_REQUEST`, log the
    result of each:
    - `set a 1; format %f $a; log local0. [expr {$a + 1}]`
    - `set a 1; format %e $a; log local0. [expr {$a + 1}]`
    - `set a 1; lsort -real [list $a 0]; log local0. [expr {$a + 1}]`
    - `set a 1; binary format d $a; log local0. [expr {$a + 1}]`
    - `set a 1; expr {double($a)}; log local0. [expr {$a + 1}]`
    - `set a 010; format %f $a; log local0. [expr {$a + 1}]`
    - and the same with a `proc g {} {format %f 1}` defined in the rule and
      `call g` before `set a 1`.
    tclsh 8.4.20 prints `2` for each of the first five and `9` for the
    sixth. If TMM prints `2.0` for any, F5 must keep declining; if it
    prints what 8.4 does, F5 units may take the 8.4 fold once it exists.
18. **A top-level statement whose head is a rule procedure.** Not on record.
    BIGIP-NAME-057 (c) measured a direct call of a top-level proc from inside
    an event (rejected, `undefined procedure`); a bare statement at the top
    level of the rule was not measured. The rule loader's refusal
    (`rule_loader_rejection` in `rust/tcl-binding/src/command_binding/rule_declaration.rs`)
    covers a registry-backed head the loader refuses and an unknown literal
    head, not a head bound to the rule's own proc, so the walk enters such a
    call. Load each as its own rule and record ACCEPT or REJECT with the
    loader message:
    - `proc bnq18p {} { return 1 }\nbnq18p\nwhen RULE_INIT { log local0. x }`
    - `proc bnq18p {} { return 1 }\nwhen RULE_INIT { log local0. [call bnq18p] }`
      (the control that must be accepted)
    - `bnq18nosuch\nwhen RULE_INIT { log local0. x }`
    Until answered, the walk keeps entering the call and the consumers that
    need a refusal stay conservative.
    Also load, each as its own rule (tests: `rule_declaration`
    `rule_loader_inventory_declines_unbraced_and_replaced_event_handlers`,
    `frozen_priority_retains_only_the_rule_loader_file_policy_value`,
    `direct_loader_keeps_later_procedure_body_without_installation_proof`):
    - (c) `bnq18nosuch\nproc bnq18q {} { return 1 }\nwhen HTTP_REQUEST { log local0. [call bnq18q] }`: is the
      whole rule refused, or only the statement? If accepted, send a request
      and record whether `bnq18q` runs.
    - (d) `proc when {args} { log local0. CUSTOM }\nwhen HTTP_REQUEST { log local0. handler }`: ACCEPT or REJECT. If accepted,
      send a request and record `handler`, `CUSTOM` or nothing.
    - (e) `set bnq18p 700\npriority $bnq18p\nwhen HTTP_REQUEST { log local0. one }` and a second rule
      `when HTTP_REQUEST priority 600 { log local0. two }` on the same virtual
      server: ACCEPT or REJECT for the first, and if accepted the order of
      `one` and `two`.
    Answers: (d) REJECT confirms that no handler can be replaced by a `proc`;
    ACCEPT with `handler` logged means a `proc when` does not replace the
    keyword. (e) is the evidence for whether a top-level variable can feed
    `priority`; without it the tests keep treating `priority $var` as not a
    declaration value.
    - (f) **Literal event and file priority spellings.** Pending a device run.
      Load separate rules for `when HTTP_REQUEST priority TOKEN { … }` and for
      `priority TOKEN` followed by `when HTTP_REQUEST { … }`. Use each exact
      spelling in turn: `10`, `010`, `+10`, `0xA`, `1_0` and
      `9223372036854775808`. Record TMOS build, acceptance and the loader's
      full message. For an accepted rule, record the sequence of its marker and
      control handlers at priorities 7, 9 and 11 in the same request. This
      distinguishes an effective priority of 8 from 10. Record any range
      refusal separately from rejection of the spelling. The event declaration
      and file default have independent outcomes. Consumers include
      `tcl_syntax::event_handler` and the rule-loader file-priority proof.
31. **What `event … disable` touches** (issue #1712 audit). Not a naming
    question; filed here because it needs a device. The registry stated it
    as a `ConnectionControl` write, the target the connection-terminating
    commands (`drop`, `reject`, `discard`) use, and now states its side
    effects as `Unknown` (`rust/tcl-registry/src/commands/irules/event.rs`).
    On one virtual server with one HTTP request per connection, record what
    each rule does and whether the connection survives:
    - `when HTTP_REQUEST { event disable; log local0. "after" }` and a second
      rule `when HTTP_REQUEST priority 600 { log local0. "second" }`
    - `when HTTP_REQUEST { event HTTP_RESPONSE disable }` with
      `when HTTP_RESPONSE { log local0. "response" }`
    - `when CLIENT_ACCEPTED { event disable all }` with
      `when HTTP_REQUEST { log local0. "request" }`
    If every connection completes and only the named events stop firing,
    the effect is event control and gets its own target; until answered it
    stays `Unknown`.
32. **`lassign` in TMM** (simulator refusal, test scrub). `tcl-irule-test` `live::tests::harness_runs_the_tmm_84_surface` runs `lassign` and the Rust VM refuses it under `f5-irules` because no list-assignment invocation grammar is selected for an F5 profile (`tcl-registry` `native_list_assignment.rs`, `list_assignment_invocation`: Tcl 8.5, 8.6, 9.x and Jim only). Not on record for 21.1.0.1. In `when HTTP_REQUEST`, log the result of each, each in its own rule load:
    - `log local0. [catch {lassign {a b c} x y} r] ; log local0. "r=$r x=$x y=$y"`
    - `log local0. [catch {lassign {a b}} r]` and `log local0. $r` (arity: tclsh 8.5 and later require a target variable list, 8.4 has no `lassign`)
    - `log local0. [catch {lassign {a b c} x y z w} r]` and `log local0. $r`
    - `log local0. [info commands lassign]`
    Confirms the test and lets `list_assignment_invocation` take an F5 row: `lassign` exists with the Tcl 8.5 grammar and its extra elements are returned (`b c` for the first line), or it is absent (`invalid command name "lassign"`), in which case the test's use of `lassign` is the claim that fails.
33. **The core builtins TMM shares with Tcl 8.4** (issue #1712). Not a
    naming question; filed here because it needs a device. Purity is derived
    from source evidence, and the evidence for these 36 builtins is the
    tcl8.4.20 C source; TMM's Tcl is F5's fork of it, so under `f5-irules`
    they are not pure (`docs/generated/semantics-coverage.md`, "Pure under Tcl
    8.4, not evidenced for F5"): `concat`, `format`, `join`, `list`,
    `llength`, `lindex`, `linsert`, `lrange`, `lreplace`, `split`,
    `info complete`, `info sharedlibextension`, `namespace qualifiers`,
    `namespace tail`, `file extension`, `file rootname`, and `string`
    `bytelength`, `compare`, `equal`, `first`, `index`, `last`, `length`,
    `map`, `match`, `range`, `repeat`, `replace`, `tolower`, `totitle`,
    `toupper`, `trim`, `trimleft`, `trimright`, `wordend`, `wordstart`.
    Run `scripts/dev/bigip-probes/suites/12-pure-builtins.tcl` through
    `tclsh8.4` for the reference lines (`ref ID RESULT`), load the rule it
    prints after `---` on one virtual server and send one HTTP request. The
    rule logs one `got ID RESULT` line per probe, the result or the error
    message of 48 calls (empty, ASCII, `\xe9`, a list with braces,
    out-of-range indices, `end-1`, `-nocase`, a bad option), with ` CHANGED`
    appended when the call changed the event's `info vars` or `info procs`.
    tclsh 8.4.20 marks none changed. A builtin is evidenced pure for
    `f5-irules` when each of its `got` lines matches its `ref` line byte for
    byte; one whose line differs keeps no purity, and the difference is filed
    as its own check.
````


## What the answers mean

No stock control applies; the lines are the answer.

## Still open

Nothing for 21.x.
