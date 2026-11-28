# How does the rule loader treat top-level statements, procs named like keywords, and priority spellings?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` section 6 items 18, 25, 29 and 30 (18 (a)–(f); TS-07; CF-01; CF-02)
- **Waiting on it:** `rule_loader_rejection` in `rust/tcl-compiler/src/command_binding/rule_declaration.rs`; `rule_loader_inventory_declines_unbraced_and_replaced_event_handlers`; `frozen_priority_retains_only_the_rule_loader_file_policy_value`; `direct_loader_keeps_later_procedure_body_without_installation_proof`; `irules_declaration_body_shape_gates_lowered_regions`; `irules_declarations_only_lower_at_the_file_surface`; `tcl_syntax::event_handler`
- **Releases wanted:** the releases in public support per F5 K5902 (owner decision, 26 November 2026); 17.1.x, 17.5.x and 21.1.x are pinned for live coverage (plan Q1)

## Why it is asked

See the source item named in **Asked by**; its text is the full question.

## What is needed

The observations the source item lists, in TMM unless it names another context.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | tmsh parser, REST | A bare top-level statement (`bnq18p`, `bnq18nosuch`, `set …`) is refused before the rule loader: tmsh `"NAME" unknown property`; REST the same message. `priority $var` is therefore unreachable. A literal `priority 700` file line loads. | [loader-a-top-level-proc-call](../../tcl/bigip-bq-loader-a-top-level-proc-call.md) · [loader-rest-a-top-level-proc-call](../../tcl/bigip-bq-loader-rest-a-top-level-proc-call.md) · [loader-rest-e2-priority-literal-control](../../tcl/bigip-bq-loader-rest-e2-priority-literal-control.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | rule loader | `proc when {args}` loads and does not replace the keyword (`handler` logged). A malformed `when` and `proc` reject the whole rule (CF-01). A `when` inside a proc body is refused: `command is not valid in the current scope` (CF-02). `proc HTTP_RESPONSE` is an ordinary proc reachable by `call`, installing no handler (TS-07). | [loader-d-proc-named-when](../../tcl/bigip-bq-loader-d-proc-named-when.md) · [loader-cf01-valid-proc-after-malformed](../../tcl/bigip-bq-loader-cf01-valid-proc-after-malformed.md) · [loader-cf02-when-nested-in-proc](../../tcl/bigip-bq-loader-cf02-when-nested-in-proc.md) · [ts07-proc-named-like-event-traffic](../../tcl/bigip-bq-ts07-proc-named-like-event-traffic.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | rule loader + traffic | Event and file priorities accept `10`, `010`, `+10`, `0xA`, `0`; `010` orders as 8, `+10` and `0xA` as 10. Refused: `1_0`, `9223372036854775808`, `1001`, `-1` (event: `unexpected extra argument`; file: `priority must be an integer value greater than or equal to 0 and less than or equal to 1000`). | [priority-order-event-010](../../tcl/bigip-bq-priority-order-event-010.md) · [priority-order-file-0xA](../../tcl/bigip-bq-priority-order-file-0xA.md) · [loader-priority-file-1001](../../tcl/bigip-bq-loader-priority-file-1001.md) |

All evidence files for this question:

- [loader-a-top-level-proc-call](../../tcl/bigip-bq-loader-a-top-level-proc-call.md)
- [loader-b-call-control](../../tcl/bigip-bq-loader-b-call-control.md)
- [loader-c-unknown-then-proc](../../tcl/bigip-bq-loader-c-unknown-then-proc.md)
- [loader-c0-unknown-top-level](../../tcl/bigip-bq-loader-c0-unknown-top-level.md)
- [loader-cf01-valid-proc-after-malformed](../../tcl/bigip-bq-loader-cf01-valid-proc-after-malformed.md)
- [loader-cf02-when-nested-in-proc](../../tcl/bigip-bq-loader-cf02-when-nested-in-proc.md)
- [loader-d-proc-named-when](../../tcl/bigip-bq-loader-d-proc-named-when.md)
- [loader-e-priority-variable](../../tcl/bigip-bq-loader-e-priority-variable.md)
- [loader-priority-event-0](../../tcl/bigip-bq-loader-priority-event-0.md)
- [loader-priority-event-010](../../tcl/bigip-bq-loader-priority-event-010.md)
- [loader-priority-event-0xA](../../tcl/bigip-bq-loader-priority-event-0xA.md)
- [loader-priority-event-10](../../tcl/bigip-bq-loader-priority-event-10.md)
- [loader-priority-event-1001](../../tcl/bigip-bq-loader-priority-event-1001.md)
- [loader-priority-event-1u0](../../tcl/bigip-bq-loader-priority-event-1u0.md)
- [loader-priority-event-9223372036854775808](../../tcl/bigip-bq-loader-priority-event-9223372036854775808.md)
- [loader-priority-event-minus1](../../tcl/bigip-bq-loader-priority-event-minus1.md)
- [loader-priority-event-plus10](../../tcl/bigip-bq-loader-priority-event-plus10.md)
- [loader-priority-file-0](../../tcl/bigip-bq-loader-priority-file-0.md)
- [loader-priority-file-010](../../tcl/bigip-bq-loader-priority-file-010.md)
- [loader-priority-file-0xA](../../tcl/bigip-bq-loader-priority-file-0xA.md)
- [loader-priority-file-10](../../tcl/bigip-bq-loader-priority-file-10.md)
- [loader-priority-file-1001](../../tcl/bigip-bq-loader-priority-file-1001.md)
- [loader-priority-file-1u0](../../tcl/bigip-bq-loader-priority-file-1u0.md)
- [loader-priority-file-9223372036854775808](../../tcl/bigip-bq-loader-priority-file-9223372036854775808.md)
- [loader-priority-file-minus1](../../tcl/bigip-bq-loader-priority-file-minus1.md)
- [loader-priority-file-plus10](../../tcl/bigip-bq-loader-priority-file-plus10.md)
- [loader-rest-a-top-level-proc-call](../../tcl/bigip-bq-loader-rest-a-top-level-proc-call.md)
- [loader-rest-c-unknown-then-proc](../../tcl/bigip-bq-loader-rest-c-unknown-then-proc.md)
- [loader-rest-c0-unknown-top-level](../../tcl/bigip-bq-loader-rest-c0-unknown-top-level.md)
- [loader-rest-e-priority-variable](../../tcl/bigip-bq-loader-rest-e-priority-variable.md)
- [loader-rest-e2-priority-literal-control](../../tcl/bigip-bq-loader-rest-e2-priority-literal-control.md)
- [loader-ts07-proc-named-like-event](../../tcl/bigip-bq-loader-ts07-proc-named-like-event.md)
- [priority-order-event-010](../../tcl/bigip-bq-priority-order-event-010.md)
- [priority-order-event-0xA](../../tcl/bigip-bq-priority-order-event-0xA.md)
- [priority-order-event-10](../../tcl/bigip-bq-priority-order-event-10.md)
- [priority-order-event-plus10](../../tcl/bigip-bq-priority-order-event-plus10.md)
- [priority-order-file-010](../../tcl/bigip-bq-priority-order-file-010.md)
- [priority-order-file-0xA](../../tcl/bigip-bq-priority-order-file-0xA.md)
- [priority-order-file-10](../../tcl/bigip-bq-priority-order-file-10.md)
- [priority-order-file-plus10](../../tcl/bigip-bq-priority-order-file-plus10.md)
- [ts07-proc-named-like-event-traffic](../../tcl/bigip-bq-ts07-proc-named-like-event-traffic.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 18:

```markdown
18. **A top-level statement whose head is a rule procedure.** Not on record.
    BIGIP-NAME-057 (c) measured a direct call of a top-level proc from inside
    an event (rejected, `undefined procedure`); a bare statement at the top
    level of the rule was not measured. The rule loader's refusal
    (`rule_loader_rejection` in `rust/tcl-compiler/src/command_binding/rule_declaration.rs`)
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
```

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 25:

```markdown
25. **TS-07, procs named like events.** Tests: `f5-xc` `event_shaped_procedure_names_do_not_select_response_event_semantics`; `tcl-diagram` `hosted_diagram_procedures_require_the_current_body_card`. Rule: `proc HTTP_RESPONSE {} { log local0. proc-ran }` and `when HTTP_REQUEST { call HTTP_RESPONSE }`. Confirms: `proc-ran` is logged on each request and no response-event handler is installed by the proc.
```

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 29:

```markdown
29. **CF-01, a valid `proc` after malformed declarations.** Test: `tcl-compiler` `lowering::tests::irules_events::irules_declaration_body_shape_gates_lowered_regions`. Load as one rule: a `when` with no body, a `proc` with a missing argument list, then `proc valid_proc {} { return ok }` and `when HTTP_REQUEST { log local0. [call valid_proc] }`. Record ACCEPT or REJECT with the loader message; if accepted, send one request. Confirms the test if the rule is rejected as a whole, or if it loads and `call valid_proc` logs `ok` (the test expects the valid procedure to be registered).
```

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 30:

```markdown
30. **CF-02, a `when` nested in a procedure.** Test: `tcl-compiler` `lowering::tests::irules_events::irules_declarations_only_lower_at_the_file_surface`. Load as one rule: `proc helper {} { when HTTP_REQUEST { log local0. nested } ; return ok }` and `when CLIENT_ACCEPTED { log local0. [call helper] }`. Record ACCEPT or REJECT with the loader message; if accepted, open a connection and send a request. Confirms the test if `helper` is registered (CLIENT_ACCEPTED logs `ok`) and the nested `when` registers no HTTP_REQUEST handler (no `nested` line).
```


## What the answers mean

Priorities are read as Tcl integers (octal leading zero) in 0..1000.

## Still open

Other releases.
