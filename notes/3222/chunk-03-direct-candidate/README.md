# Direct increment forwarding candidate

Candidate `6f0429ad8` is based on the final release baseline `033572f50`. The focused CLI regressions pass for O102 direct forwarding and O100 command-head interpolation and expansion. An unrelated quoted `puts` argument can still be forwarded. Independent review reproduced the expanded-head miss on `afa686c46`; the latest checkpoint addresses it. The shared landed helper already handles relative-qualified renamed heads, and the replay includes their direct form.

| Build and profile | Matching release or generic | All profile and release combinations |
| --- | ---: | ---: |
| `033572f50`, full | 69/100 | 207/300 |
| `6f0429ad8`, full | 96/100 | 258/300 |
| `6f0429ad8`, full with O119 disabled | 100/100 | 264/300 |

The four matching-profile full failures all reproduce with only O119 enabled on the release baseline. [Separate packing evidence](../chunk-03-o119-baseline/README.md)

Every row compares stdout, stderr, exit status and the result and completion code through `source` on the five Tcl pins. The candidate passes the five-dialect CLI freshness probe and all 675 archived C351, C348/C349 and #3001 controls.
