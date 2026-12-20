# Literal uplevel in direct source evaluation

PR #3216 review found that direct-file `uplevel 0` discarded the literal
body’s source location. The pinned 8.5.19, 8.6.18, 9.0.5 and 9.1.0 shells
report source lines 6 and 8 for the two literal bodies in [script.tcl](script.tcl).
They report local eval locations for the dynamically supplied body and
literal `uplevel` inside a compiled procedure. In stdin mode all four
frames are unlocated. On explicit `source`, Tcl 8.5 reads the file directly
and preserves the first two source locations. The newer releases compile
it and report unlocated frames.

The fail-first test at `c02cbfe66` confirmed the published TclVM path
reports all four as unlocated in direct file mode. `892883201` gives the
existing `Uplevel` command-frame context the literal body location from
the existing frame metadata when the caller is evaluating a file directly.
The refreshed tests and gates are running.

[Review discussion](https://github.com/bitwisecook/tcl-lsp/pull/3216#discussion_r4992974446)

The exact corrected TclVM passed all 39 CLI tests and all 12 file, stdin
and explicit-source comparisons across the four applicable manifest pins.
The branch merged current `rust` `602becf29` at `569a9f084`. The upstream
changes update BIG-IP dependencies and drift checks outside the runtime
owners. Publication gates are rerunning on the synced tree.
