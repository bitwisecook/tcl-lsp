# #3222 independent comparison against the native Tcl oracle

Per A00.49, five native Tcl pins and chunk 06's published [native outcome matrix](../chunk06/README.md) were used to check a separately built CLI from chunk 04's public `7e05805ebf` checkpoint. The fixtures use the same two operand forms, two local slot forms and five signed-edge or ordinary inputs as chunk 06. Their `puts` runs inside the procedure so the reported interpolation path is exercised. The original results agree with chunk 06's native matrix in all 600 comparisons, including stdout, stderr, exit status and the completion code and result through `source`.

| CLI revision | Generic or matching profile | All profile and Tcl combinations |
| --- | ---: | ---: |
| `fcdd6e7e4` baseline | 192/200 | 576/600 |
| `7e05805ebf` candidate | 200/200 | 588/600 |

The eight baseline mismatches in generic or matching profiles are variable amount rewrites for local scalars at both signed wide integer edges, on both Tcl 9 pins. The candidate preserves those dispatches. The 12 remaining rows apply Tcl 8-specific rewrites to Tcl 9. This checks the pre-merge checkpoint. The owner and steward retain clean merged verification.

`candidate-fresh.json` contains the five-dialect diagnostic probe with `--require-fresh --show-suppressed`. Run `replay.py --binary PATH --tcl-bin DIRECTORY --output PATH` to build a result matrix and `compare-native.py PATH` to compare it with the checked-in native oracle.
