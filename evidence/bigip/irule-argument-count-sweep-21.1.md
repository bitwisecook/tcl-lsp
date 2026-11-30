# Does the rule loader's event verdict depend on the number of arguments? (BIG-IP 21.1)

Asked by plan Q15 (`docs/work/name-handling/plan.md`): the per-form matrix
([irule-subcommand-event-matrix-21.1](irule-subcommand-event-matrix-21.1.md)) measured each form with no arguments only.
Question file: [command-event-compile-matrix](questions/command-event-compile-matrix.md).

## Method

`scripts/dev/bigip-probes/bq/argmatrix.py` loaded, with `tmsh load sys config merge file … verify` on BIG-IP 21.1.0.1
build 0.0.26 (28–30 November 2026), every bare command and every subcommand form (1,240) followed by one, two and
three arguments `x`, inside `when EVENT { if {0} { … } }`. Events: every event in which the zero-argument form was
refused or warned (up to six) and up to six where it was valid. 29,283 cells; raw results in
[`results/21.1-argument-count-sweep.json`](../../scripts/dev/bigip-probes/results/21.1-argument-count-sweep.json).

Every cell whose classification changed from the zero-argument verdict (2,102 cells, with the matching zero-argument
cells) was loaded again one form per rule and the loader's full messages kept:
[`results/21.1-argument-count-verify.json`](../../scripts/dev/bigip-probes/results/21.1-argument-count-verify.json)
(`event|form|argument count` → messages `[kind, text, source]`).

## Results

1. **Argument errors come at two severities.** Hard errors refuse the rule (`unexpected end of arguments;expected
   argument spec:KEY`, `unexpected token(s): ' x'`, `invalid argument x; expected syntax spec: (…)`). Other argument
   checks are reported as a warning wrapped in "The following errors were not caught before. Please correct the script
   in order to avoid future disruption." and the rule loads. At least 101 commands have such warning-level argument
   checks (e.g. `ASN1::element`, `PSC::ip_address`, `DHCPv4::option`, `URI::path`, `AAA::acct_send`, `ADAPT::*`,
   `CLASSIFY::*`). The first sweep counted these as event-context warnings; they are not.
2. **The messages carry the checker's syntax specs**, e.g. `ASN1::element`: `(byte_offset|init|length|next|size|tag)`;
   `CRYPTO::decrypt`: `(-alg|-ctx|-final|-iv|-key|-padding)`; `GTP::ie`:
   `(append|count|exists|get|info|insert|list|remove|set)`; `HTTP::header insert_modssl_fields`: `(addr|port)`.
3. **An argument error suppresses the event check.** Of 788 event/form pairs re-checked, 23 had an event verdict that
   changed with the argument count; in 18 every cell without an event error had an argument error instead.
4. **A matched form's own event constraint replaces the command's default list.** `ACCESS::perflow get` with no key
   matches no form and is refused in `ACCESS2_POLICY_EXPRESSION_EVAL`, `AVR_CSPM_INJECTION`, `ECA_REQUEST_ALLOWED`,
   `ECA_REQUEST_DENIED` (the command's default list); `ACCESS::perflow get x` matches `get KEY`
   (`jet_checkEvent {{allow ALL}}`) and loads in all four.
5. **A checker defect.** `ACCESS::session modify x` (one to three arguments) matches two grammar forms (`modify …` and
   `ACCESS_SESSION_COMMAND …`); the checker reports `internal error "internal error:ambiguious command definition"` and
   then refuses the event (`ACCESS2_POLICY_EXPRESSION_EVAL`), although `ACCESS::session modify` with no arguments loads.
6. Structural words (`when`, `proc`, `priority`, `timing`) followed by arguments inside a handler are refused with
   `command is not valid in the current scope`, whatever the count.

## What this means for the registry

- Per-event availability is per form, and it applies only when the form matches its arguments; with no matching form
  the command-level list applies. Argument-count alone never changed the event verdict otherwise.
- The registry should record, per form, whether the loader enforces its arguments as an error or a warning (finding 1).
- `ACCESS::session modify` with arguments in `ACCESS2_POLICY_EXPRESSION_EVAL` is refused by the loader although it
  is valid by the grammar: model as a loader defect, not as an event restriction.
