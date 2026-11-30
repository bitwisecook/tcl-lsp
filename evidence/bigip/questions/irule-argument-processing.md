# For each iRule command, what argument processing does BIG-IP enforce: order, required/optional parts, options and option values, types and arity?

- **Status:** answered on 21.1 (all five families at load time and run time)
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
| 2026-11-30 | 21.1.0.1 build 0.0.26 | rule loader + TMM | 1,022 commands, 6,629 generated calls, all five families verified at both layers (LTM 783/829, APM 42/42, ASM 102/102, AFM 11/11, GTM 37/38 commands run-time-verified). Loader (checker grammar) and TMM (C parser) are both authoritative and differ: 457 commands emit a run-time `wrong # args: should be` signature fuller than the checker's; the loader is stricter on a trailing extra argument (193 calls it refused and TMM ran), TMM stricter on an option's own arguments (471 calls the loader accepted and TMM rejected). 28 grammar commands are not live iRule commands (structural keywords, GTM-only getters, profile-gated commands). | [irule-argument-processing-21.1](../irule-argument-processing-21.1.md) · [`results/21.1-argument-processing.json`](../../../scripts/dev/bigip-probes/results/21.1-argument-processing.json) |

## What the answers mean

Each form has two parameter specs, load-time (checker) and run-time (TMM); the registry should carry both. Arity is checked at both layers, the loader stricter on extra arguments. The 28 context-only commands need their event or profile, not an unknown-command flag.

## Still open

ASM request-done getter context (the `ASM_REQUEST_DONE` event did not fire on this VE, so getters report they need it; mutators and arity/type are verified); a few GTM commands that end DNS resolution before logging.
