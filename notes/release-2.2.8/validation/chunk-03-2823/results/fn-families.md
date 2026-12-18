| family | fixtures | FN cells (fixed) |
|---|---|---|
| Older: writer command output not tainted even without an alias (regexp/regsub/scan/binary scan/incr) | 20 | 100 |
| Older: taint source not recognised ($::argv, $::env(..), global argv, top-level $env()) | 17 | 85 |
| Older: sink not registered (after / trace add variable / namespace eval) or nested in another command (close [open |$x w], puts [eval $x]) | 18 | 90 |
| Older: cross-proc flow (upvar 1/2, upvar #0, global, namespace var written in a helper; caller var read in a helper) | 27 | 134 |
| Older: write hidden in a callback or another interpreter alias (trace callback, interp alias to upvar) | 3 | 15 |
| Older: namespace-eval frame resolution (8.x falls back to global), variable link read from another frame | 4 | 15 |
| Exposed: alias to an array element, a whole array, or an element named by $k | 27 | 131 |
| Exposed: qualified-name twins at the root frame (nq::x vs ::nq::x, :::x, upvar 0 ::nq::x read as nq::x, variable v read by name) | 7 | 35 |
| Exposed: alias taint is lost when the value leaves the proc through return or a call argument | 2 | 10 |
| Exposed: upvar with {*} expansion or a computed link name (opaque; #3095 lists the computed one) | 15 | 65 |
| Exposed: write through an uplevel/apply script reaching the aliased cell | 3 | 14 |
| Exposed: array set through an alias or global link | 1 | 5 |
| unclassified | 0 | 0 |

unclassified fixtures: 

### members

**Older: writer command output not tainted even without an alias (regexp/regsub/scan/binary scan/incr)**

a-upvar0-binscan-fwd, a-upvar0-binscan-rev, a-upvar0-incr-fwd, a-upvar0-incr-rev, a-upvar0-regexp-fwd, a-upvar0-regexp-rev, a-upvar0-regsub-fwd, a-upvar0-regsub-rev, a-upvar0-scan-fwd, a-upvar0-scan-rev, l-direct-binscan, l-direct-incr, l-direct-regexp, l-direct-regsub, l-direct-scan, l-direct-top-binscan, l-direct-top-incr, l-direct-top-regexp, l-direct-top-regsub, l-direct-top-scan

**Older: taint source not recognised ($::argv, $::env(..), global argv, top-level $env())**

f-src-argv_c-direct, f-src-argv_c-global, f-src-argv_c-upvar0, f-src-argv_g-direct, f-src-argv_g-global, f-src-argv_g-upvar0, f-src-env-top-root, f-src-env-top-root-rev, f-src-env-top-via-alias, f-src-env_c-direct, f-src-env_c-global, f-src-env_c-upvar0, l-direct-global-argv-colon, l-direct-global-env-colon, l-direct-top-argv-colon, l-direct-top-env, l-direct-top-env-colon

**Older: sink not registered (after / trace add variable / namespace eval) or nested in another command (close [open |$x w], puts [eval $x])**

e-sink-after-direct, e-sink-after-global, e-sink-after-root, e-sink-after-upvar0, e-sink-nseval-direct, e-sink-nseval-global, e-sink-nseval-root, e-sink-nseval-upvar0, e-sink-open-direct, e-sink-open-global, e-sink-open-root, e-sink-open-upvar0, e-sink-trace-direct, e-sink-trace-global, e-sink-trace-root, e-sink-trace-upvar0, m-open-nested-close, m-sink-mid-statement

**Older: cross-proc flow (upvar 1/2, upvar #0, global, namespace var written in a helper; caller var read in a helper)**

g-global-cross, g-proc-arg-passed-by-name-upvar, g-upvar-hash0-cross, g-upvar-level1-in-top, h-apply-lambda-upvar, h-caller-writes-helper-sinks, h-caller-writes-helper-sinks-byname, h-helper-global-write-proc-sink, h-helper-global-write-proc-sink-colon, h-helper-global-write-top-sink, h-helper-global-write-top-sink-colon, h-helper-ns-var, h-helper-ns-var-sink-inside, h-helper-upvar1-write, h-helper-upvar1-write-byname, h-top-writes-helper-sinks-colon, h-top-writes-helper-sinks-global, h-uplevel-body-sink, h-upvar-chain-through-callee, h-upvar2-two-levels, k-sink-via-proc-arg, k-sink-via-return, k-upvar-1-vs-0-same-name, k-upvar-2-reaches-outer, m-global-helper-sink, m-global-helper-write, m-upvar-hash1-nested

**Older: write hidden in a callback or another interpreter alias (trace callback, interp alias to upvar)**

g-interp-alias-upvar, g-trace-write, m-trace-write

**Older: namespace-eval frame resolution (8.x falls back to global), variable link read from another frame**

b-variable-in-nseval-abs-write, b-variable-in-nseval-write-abs-read, k-nseval-global-link-x, k-nseval-x-vs-colon-x

**Exposed: alias to an array element, a whole array, or an element named by $k**

d-arr-append-elem-fwd, d-arr-append-elem-rev, d-arr-append-var-key-elem-alias, d-arr-append-whole-fwd, d-arr-append-whole-rev, d-arr-array-set, d-arr-dict-through-alias, d-arr-gets-elem-fwd, d-arr-gets-elem-rev, d-arr-gets-var-key-elem-alias, d-arr-gets-whole-fwd, d-arr-gets-whole-rev, d-arr-global-array, d-arr-global-array-rev, d-arr-lappend-elem-fwd, d-arr-lappend-elem-rev, d-arr-lappend-var-key-elem-alias, d-arr-lappend-whole-fwd, d-arr-lappend-whole-rev, d-arr-ns, d-arr-root, d-arr-set-elem-fwd, d-arr-set-elem-rev, d-arr-set-var-key-elem-alias, d-arr-set-whole-fwd, d-arr-set-whole-rev, i-array-300

**Exposed: qualified-name twins at the root frame (nq::x vs ::nq::x, :::x, upvar 0 ::nq::x read as nq::x, variable v read by name)**

b-nseval-nested-rel, b-root-ns-qualified, b-root-ns-qualified-rev, b-root-triple-colon-read, b-root-triple-colon-write, b-upvar-0-toplevel-ns-target, b-variable-toplevel

**Exposed: alias taint is lost when the value leaves the proc through return or a call argument**

m-alias-arg-flow, m-alias-return-flow

**Exposed: upvar with {*} expansion or a computed link name (opaque; #3095 lists the computed one)**

a-dyn_alias-set-fwd, a-dyn_alias-set-rev, a-dyn_target-set-fwd, a-dyn_target-set-rev, a-upvar_level0_expand-append-fwd, a-upvar_level0_expand-append-rev, a-upvar_level0_expand-dictset-fwd, a-upvar_level0_expand-dictset-rev, a-upvar_level0_expand-gets-fwd, a-upvar_level0_expand-gets-rev, a-upvar_level0_expand-lappend-fwd, a-upvar_level0_expand-lappend-rev, a-upvar_level0_expand-set-fwd, a-upvar_level0_expand-set-rev, k-alias-created-in-loop-pos

**Exposed: write through an uplevel/apply script reaching the aliased cell**

g-write-through-uplevel-alias, g-write-through-uplevel-global, k-apply-wrapped-link

**Exposed: array set through an alias or global link**

k-arr-alias-wholearray-pos
