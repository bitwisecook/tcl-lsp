# C3 candidate product replay

Fresh CLI and settled LSP agree on all 38 comparisons on Tcl 8.6 and 9.0 profiles at `091e5fd`. The successful same-command case is clear. The reverse-order control warns at CLI 3:16 and zero-based LSP 2:15. The getter, mixed reads, other-frame, literal rebound command, variable trace, nested and prefixed registration, and all four computed-trace registration controls retain W210. [Candidate results](candidate-results.tsv) · [Binary provenance and fixture hashes](candidate-provenance.json) · [The 95 native controls](../chunk02-native/README.md)

Both products are silent on the supplementary computed-setter controls `execution-trace-dispatched-set` and `rebound-dispatched-set`. Both programs fail natively. The before-fix products at `1b39ab5` are also silent in all four paired comparisons. The same-frame proof is restricted to retained, trusted literal commands. [Computed-setter baseline](dynamic-baseline-results.tsv) [Native supplementary outcomes](../chunk02-native/results.tsv)

The manual timing used three interleaved CLI diagnostic runs per combination on the Tcl 8.6 profile. Each file contains 24 procedures. Both binaries report zero W210 on the no-alias input. The original binary reports 24 warnings on the alias input and the candidate reports zero. The two revisions also differ in code outside C3. Other builds were active, and the spread in CPU and wall times limits the comparison. The two passing source-observer tests check word positions and one segmentation per bracket interior.

| Input | Median CPU at 1b39ab5 | Median CPU at 091e5fd |
| --- | ---: | ---: |
| no-alias | 5.770 s | 6.268 s |
| scalar-alias | 7.622 s | 7.166 s |

[Timing results](timing-results.tsv) · [No-alias input](timing-no-alias.tcl) · [Alias input](timing-scalar-alias.tcl)
