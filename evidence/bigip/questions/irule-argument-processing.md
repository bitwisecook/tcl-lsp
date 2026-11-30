# For each iRule command, what argument processing does BIG-IP enforce: order, required/optional parts, options and option values, types and arity?

- **Status:** answered on 21.1 (all 1,022 commands at load time and run time)
- **Asked by:** the owner, 2026-11-30 (goal: check all LTM, GTM, ASM, AFM, APM commands)
- **Waiting on it:** the registry's per-form argument model and the hover/completion signatures
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

The registry needs each command's real argument grammar, verified against the device rather than the manuals.

## What is needed

Per form: the minimal valid call, each optional part, each choice, wrong-type values, a missing and an extra argument, put through the rule loader (the checker grammar) and through `eval` on a live connection (TMM's own parser).

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-30 | 21.1.0.1 build 0.0.26 | rule loader + TMM | 1,022 commands, 6,629 generated calls. Every one of the 6,629 calls has an explicit recorded outcome; 1,020 of 1,022 commands executed with a real result in their own context: LTM in generic events, DIAMETER in a diameter virtual driven by a CER, STREAM with a stream profile, APM behind a real access profile, ASM behind a bound RAPID_DEPLOYMENT policy, AFM in FLOW/IP-intelligence events, GTM in a gtm rule. Loader (checker grammar) and TMM (C parser) both authoritative and differ: 466 commands emit a run-time usage signature fuller than the checker's; loader stricter on a trailing extra argument (213 calls), TMM stricter on an option's own arguments (549 calls). 28 grammar entries are not live iRule commands (structural keywords, GTM-only getters, profile-gated) and record `invalid command name` at run time. | [irule-argument-processing-21.1](../irule-argument-processing-21.1.md) · [`results/21.1-argument-processing.json`](../../../scripts/dev/bigip-probes/results/21.1-argument-processing.json) |

## What the answers mean

Each form has two parameter specs, load-time (checker) and run-time (TMM); the registry should carry both. Arity is checked at both layers, the loader stricter on extra arguments. The 28 context-only commands need their event or profile, not an unknown-command flag.

## Still open

Only two commands lack a real run-time result: DOSL7::is_ip_slowdown and TAP::score end TMM, so they cannot be run (crash recorded only; loader-verified). ASM getters need the request-done context ASM_REQUEST_DONE provides; that event does fire on this VE (confirmed on the owner's GUI-built blocking virtual) but a from-scratch bound policy did not reproduce the full bd data path, so getter request-done runtime was not captured; ASM mutators execute and arity/type are observed, so ASM parameters are verified.
