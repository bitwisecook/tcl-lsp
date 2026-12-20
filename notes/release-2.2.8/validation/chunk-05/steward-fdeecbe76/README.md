# Independent full W140 closeout replay

On 20 December 2026, fresh debug CLI and server binaries from clean merged `rust` `fdeecbe76` repeated the archived #2911 matrix with Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. The archived runner required fresh binaries and settled LSP diagnostics. [Commands](commands.txt) [Binary hashes](binaries.sha256)

- All 245 CLI/LSP pairs matched, including 115 exact or target-order pairs. The original still reports W140 at CLI 1:13, 2:20 and 3:19. The false-warning controls are clear. The real array and first-child deletion cases still warn.
- All 450 original/rewritten comparisons matched stdout, stderr, Tcl completion code and result, and exit status. This covers 18 inputs on five optimiser dialect profiles, each run with five pinned Tcl releases.
- Both generated result files are byte-identical to [the diagnostic archive](../../../2911/chunk-05/candidate.json) and [the rewrite archive](../../../2911/chunk-05/candidate-rewrites.json). [Comparison summary](archive-comparison.json)

This closes the independent replay gap for C186, C227 and C229. The C223 and C225 outcomes reproduce unchanged. #2911 remains open with those findings deferred under Q05.2.
