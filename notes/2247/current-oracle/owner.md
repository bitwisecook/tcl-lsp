# Qualified dict with parity

The qualified and ensemble scripts both print 1 and ok on pinned Tcl 8.6.18 and 9.0.5, with empty stderr and zero exit status. The existing code drafts all pass apply-check. Runtime verification here did not include a new language-server build.

There are two local corrections to verify. In SSA, when resolved source operands have both a VarRead and a VarWrite role, keep the by-name read alongside its definition. Reject expanded or ambiguous layouts and mismatched source and canonical argument indices. Preserve genuine string substitution reads. The analyser's existing resolved hook also needs the source operand offset, so the direct spelling uses the same dictionary-body facts as the ensemble invocation. Preserve the intentional W143 private-command hint and the already-correct W002 suppression. Test a rebound qualified command, an unused variable and the normal ensemble form.
