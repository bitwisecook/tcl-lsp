# #3016 regex hexadecimal escape baseline

The [14 fresh product runs](baseline.jsonl) cover TclVM and standalone built from `32922c361806df1cb37cd803d4726a3040ca3a06`. The references were Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.4, 9.0.5, 9.1b0 and 9.1.0, using `LC_ALL=C.UTF-8`.

The [fixture](hex-escape.tcl) confirms neither Rust runtime matches the old Tcl 8.4/8.5 grammar. Both match Tcl 8.6 and later, including the missing-digit refusal. The old native lexer consumes up to 255 digits and accumulates the character in its unsigned character type. This is observable with the 255-digit limit, a following digit and the `\x10041` wrap control. Both bracket expressions and `regsub` use the same release rule.

Thread the release's escape policy through the existing `tcl-cmd-core::regex` compile flags to the `tcl-regex` lexer. The current two-digit path has its own bounds and does not model the legacy accumulation. Keep the same policy for regex compilation in both runtime adapters and for any release-specific optimiser or editor query. Include the policy in any compiled-pattern identity that can serve more than one release.
