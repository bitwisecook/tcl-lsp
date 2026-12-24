---
name: tcl-analysis
description: Analyse Tcl and BIG-IP iRules with tcl-LSP diagnostics.
---

# Tcl and iRules analysis

1. Establish the intended Tcl release or BIG-IP dialect. Use `f5-irules` for an iRule body. Preserve the rule name and original file location when reviewing an embedded rule.
2. Run `analyze` for diagnostics and symbols, `validate` for grouped checks, and `review` for security and thread-safety findings. A suppressed finding is evidence of a configured decision and includes its reason.
3. Check what the source is intended to match before changing a regex, path or query accessor. Preserve captures, matching scope, normalization policy, and empty-versus-absent values. Verify a rewrite with a positive example and a nearby negative control.
4. For iRules, consider the event, profiles, connection side, and state lifetime. A later handler can observe an earlier handler's effects. Check request and connection boundaries separately.
5. Report each finding with its diagnostic code, source location, observed behavior, and a proposed correction. Identify release or configuration assumptions that need confirmation.
