# Independent C6 rename replay

On 20 December 2026, run [the archived C6 runner](../../../../2992/chunk-07/handoff/run-c6.py) against the clean `fdeecbe76` server, with each input in a separate workspace and `--require-fresh` enabled. The run covered Tcl 8.5.19, 8.6.18, 9.0.5 and 9.1.0.

For each profile, the glob-preserving rename to `worker` made two edits and the literal export rename to `job` made three. All eight original/edited pairs returned status zero, stdout `1` followed by a newline, and empty stderr. The four glob-breaking changes to `job` were refused with zero edits. [Results](results.txt)

Both original fixtures exited one on Tcl 8.4.20 at the expected missing `namespace ensemble` boundary. [Glob error](glob-8.4.stderr) [Literal error](literal-8.4.stderr)
