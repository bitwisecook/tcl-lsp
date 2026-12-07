# #2733 deletion guard in iRules

The failed completion test runs `eval {rename clock {}}` in an event.
The current CLI's active registry exposes eval but does not expose rename.
The exact probe reports IRULE2004 on rename, stating that TMM owns the
command and that runtime eval can reach it. That explains both misses:
the analyser cannot dispatch the active registry's rename hook, and the
body is literal so the dynamic-provider check does not widen. Explorer
IR has already inlined eval to a generic rename call, which does not
carry a known registry transition. The named-subject mutation query
ignores generic dynamic uncertainty and so cannot veto this path.

The eval descriptor has DYNAMIC_EVAL_BODY and is admitted in ordinary
event/procedure bodies. The existing iRules expression/body dispatcher
already tests that trait, before it distinguishes a hidden evaluated
head from a literal one. A narrow completion veto belongs at this
point, using the same registry fact. This conservative first slice
withholds the event rows whenever such a runtime evaluator is present.
The general dynamic-provider flag keeps its current criteria.

Clearing stored rows and their original body list alone is insufficient:
analyse_body captures body eligibility before it enters its command
loop. Later calls in the same body can add rows again. Use a run-level
veto checked when results are published. It should apply across all
event rows since command-table changes can persist across handlers. For
the original EOF event use its already recovered body commands to
answer the same registry question before projecting its terminal
substitution. Normal diagnostic dispatch skips the unclosed outer body.
There is no additional parse in either branch.

This direct-host guard covers the measured witness. An evaluator
introduced solely by a nested command substitution is a separate
provenance case. The direct body dispatcher does not run for that
nested head, so blanket claims of runtime identity still depend on
the existing compilation-unit proof or a future hook in the already
running nested-recovery owner.
