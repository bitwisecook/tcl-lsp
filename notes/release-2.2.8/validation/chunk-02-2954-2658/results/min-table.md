| id | tclsh8.6 | tclsh9.1 | base0 8.6 | base1 8.6 | fixed 8.6 | fixed 9.1 | note |
|---|---|---|---|---|---|---|---|
| m01-alias-toplevel | OK | OK | 2:26'target' | 2:26'target' | 2:26'target' | 2:26'target' | #3096 global-frame alias (brief example verbatim) |
| m01b-alias-proc-control | OK | OK | 3:30'target' | 3:30'target' | - | - | #3096 control (fixed clears) |
| m02-alias-incr | OK | OK | 3:29'target' | 3:29'target' | 3:29'target' | 3:29'target' | alias via incr |
| m02b-alias-append | OK | OK | 3:33'target' | 3:33'target' | 3:33'target' | 3:33'target' | alias via append |
| m02c-alias-lappend | OK | OK | 3:34'target' | 3:34'target' | 3:34'target' | 3:34'target' | alias via lappend |
| m02d-alias-dictset | OK | OK | 3:37'target' | 3:37'target' | 3:37'target' | 3:37'target' | alias via dict set |
| m03-alias-dq | OK | OK | 3:25'target' | 3:25'target' | 3:25'target' | 3:25'target' | alias double-quoted word |
| m03b-alias-expr | OK | OK | 3:5'target' | 3:5'target' | 3:5'target' | 3:5'target' | alias inside expr |
| m03c-alias-if | OK | OK | 3:8'target' | 3:8'target' | 3:8'target' | 3:8'target' | alias in if cond |
| m03d-alias-while | OK | OK | 3:11'target' | 3:11'target' | 3:11'target' | 3:11'target' | alias in while cond |
| m03e-alias-expand | OK | OK | 3:40'target' | 3:40'target' | 3:40'target' | 3:40'target' | alias with expansion |
| m04-alias-chain | OK | OK | 4:27't' | 4:27't' | 4:27't' | 4:27't' | alias of alias |
| m04b-alias-arrelem | OK | OK | 3:27'a(k)' | 3:27'a(k)' | 3:27'a(k)' | 3:27'a(k)' | alias to array element |
| m04c-alias-two | OK | OK | 4:27'a2' | 4:27'a2' | 4:27'a2' | 4:27'a2' | two aliases of one target |
| m05-arr-dynidx | OK | OK | 3:30'a' | 3:23'k' | 3:23'k' | 3:23'k' | array write/read same dynamic index |
| m05b-arr-litidx | OK | OK | - | - | - | - | control literal index |
| m06-rename-in-proc | OK | OK | 3:28'x' | 3:28'x' | 3:28'x' | 3:28'x' | rename builtin inside proc |
| m06b-rename-top | OK | OK | 2:24'x' | - | - | - | control top-level |
| m06c-ialias-in-proc | OK | OK | 3:26'x' | 3:26'x' | 3:26'x' | 3:26'x' | interp alias to builtin inside proc |
| m07-gets-order | FAIL(x) | FAIL(x) | - | - | - | - | read before gets writer |
| m07b-regexp-order | FAIL(x) | FAIL(x) | - | - | - | - | read before regexp writer |
| m07c-lassign-order | FAIL(x) | FAIL(x) | - | - | - | - | read before lassign writer |
| m07d-catch-order | FAIL(x) | FAIL(x) | - | - | - | - | read before catch writer |
| m07e-arrayset-order | FAIL(x(k)) | FAIL(x(k)) | - | - | - | - | read before array set writer |
| m07f-set-control | FAIL(x) | FAIL(x) | - | 1:12'x' | 1:12'x' | 1:12'x' | control read before set |
| m08-while-cond-order | FAIL(z) | FAIL(z) | - | - | - | - | frozen loop: read then write in cond |
| m08b-while-or-order | FAIL(k) | FAIL(k) | - | - | - | - | frozen loop: read then write (or) |
| m08c-expr-order | FAIL(x) | FAIL(x) | - | - | - | - | plain expr braced: read then write |
| m08d-if-order | FAIL(x) | FAIL(x) | - | - | - | - | if cond read then write |
| m08e-expr-ternary | FAIL(x) | FAIL(x) | - | - | - | - | ternary cond read |
| m08f-foreach-list-order | FAIL(k) | FAIL(k) | - | - | - | - | foreach list read then write |
| m08g-while-control | OK | OK | - | - | - | - | control: frozen loop incr then read (8.5+) |
| m09-foreach-val | OK | OK | 1:33'x' | 1:33'x' | 1:33'x' | 1:33'x' | foreach loop var after nested foreach |
| m09b-if-body-write | OK | OK | 1:29'x' | 1:29'x' | 1:29'x' | 1:29'x' | nested if body writes |
| m09c-subst-write | OK | OK | 1:32'x' | 1:32'x' | 1:32'x' | 1:32'x' | subst executes writer |
| m09d-eval-args | OK | OK | 1:27'x' | 1:27'x' | 1:27'x' | 1:27'x' | eval of writer |
| m09e-time-write | OK | OK | 1:29'x' | 1:29'x' | 1:29'x' | 1:29'x' | time body writer |
| m09f-switch-body | OK | OK | - | - | - | - | switch body writer |
| m10-interp-eval | OK | OK | 1:39'x' | 1:39'x' | 1:39'x' | 1:39'x' | interp eval {} same interp |
| m10b-uplevel-hash | OK | OK | 1:35'x' | 1:35'x' | 1:35'x' | 1:35'x' | uplevel #0 at global |
| m11-dictwith-stmt | FAIL(x) | FAIL(x) | - | - | - | - | dict with on unset var, statement level |
| m11b-dictupdate-stmt | FAIL(x) | FAIL(x) | - | - | - | - | dict update on unset var |
| m11c-lset-stmt | FAIL(x) | FAIL(x) | - | - | - | - | lset on unset var |
| m12-rebound-set-read | FAIL(x) | FAIL(x) | - | - | - | - | rebound set then read |
| m12b-rebound-incr-read | FAIL(x) | FAIL(x) | - | - | - | - | rebound incr then read |
| m13-unset-trace-recreate | OK | OK | 4:6'x' | 4:6'x' | 4:6'x' | 4:6'x' | unset trace recreates |
| m14-wtrace-unset | FAIL(x) | FAIL(x) | - | - | - | - | write trace unsets target (TP expected) |
| m15-read-trace | OK | OK | - | - | - | - | read trace creates var |
| m16-alias-protected | OK | OK | 3:38'target' | 3:38'target' | 3:38'target' | 3:38'target' | alias write in catch (PR says retained) |
| m17-alias-eval | OK | OK | 3:37'target' | 3:37'target' | 3:37'target' | 3:37'target' | alias write via eval |
| r01-idx-set-puts | OK | OK | - | 2:13'k' | 2:13'k' | 2:13'k' | NEW-IN-#3092: index var set by earlier statement reported unset |
| r01b-idx-incr-proc | OK | OK | - | 3:20'key' | 3:20'key' | 3:20'key' | NEW-IN-#3092 realistic counter idiom |
| r01c-idx-lappend-host | OK | OK | - | 3:27'key' | 3:27'key' | 3:27'key' | NEW-IN-#3092 lappend host |
| r01d-idx-foreach-key | OK | OK | - | 3:24'key' | 3:24'key' | 3:24'key' | NEW-IN-#3092 foreach-bound index |
| r01e-idx-dq | OK | OK | - | 2:14'k' | 2:14'k' | 2:14'k' | NEW-IN-#3092 dq host |
| r01f-idx-param-control | OK | OK | - | - | - | - | control: proc parameter index (clear) |
| r01g-idx-return-control | OK | OK | - | - | - | - | control: return host (clear) |
| r01h-idx-set-host-control | OK | OK | - | - | - | - | control: set host (clear) |
| r01i-idx-lit-control | OK | OK | - | - | - | - | control: literal index (clear) |
| r01j-idx-v-both | OK | OK | - | 3:17'k',3:21'v' | 3:17'k',3:21'v' | 3:17'k',3:21'v' | NEW-IN-#3092 reports k and v |
| r01k-global-array | OK | OK | - | 3:22'key' | 3:22'key' | 3:22'key' | NEW-IN-#3092 qualified array |
| g01-alias-stmt-before-link | OK | OK | 4:30'target' | 4:30'target' | 4:30'target' | 4:30'target' | #3096 narrow: statement before upvar defeats proof |
| g01b-alias-stmt-between | OK | OK | 4:30'target' | 4:30'target' | 4:30'target' | 4:30'target' | #3096 narrow: statement between upvar and host |
| g01c-alias-puts-between | OK | OK | 4:30'target' | 4:30'target' | 4:30'target' | 4:30'target' | #3096 narrow: puts between |
| g01d-alias-second-upvar | OK | OK | 4:30'target' | 4:30'target' | 4:30'target' | 4:30'target' | #3096 narrow: second upvar |
| g02-alias-set-host | OK | OK | 3:31'target' | 3:31'target' | 3:31'target' | 3:31'target' | #3096 narrow: set host |
| g02b-alias-return-host | OK | OK | 3:32'target' | 3:32'target' | 3:32'target' | 3:32'target' | #3096 narrow: return host |
| g02c-alias-lappend-host | OK | OK | 3:37'target' | 3:37'target' | 3:37'target' | 3:37'target' | #3096 narrow: lappend host |
| g02d-alias-in-foreach | OK | OK | 4:34'target' | 4:34'target' | 4:34'target' | 4:34'target' | #3096 narrow: host inside foreach body |
| g02e-alias-in-if | OK | OK | 4:34'target' | 4:34'target' | 4:34'target' | 4:34'target' | #3096 narrow: host inside if body |
| g02f-alias-concat-word | OK | OK | 3:23'target' | 3:23'target' | 3:23'target' | 3:23'target' | #3096 narrow: compound word |
| g02g-alias-intervening-sub | OK | OK | 3:48'target' | 3:48'target' | 3:48'target' | 3:48'target' | #3096 narrow: intervening substitution |
| g02h-alias-comment-control | OK | OK | 4:30'target' | 4:30'target' | - | - | control: comment between (clear) |
| g03-rename-in-proc-ialias | OK | OK | 3:26'x' | 3:26'x' | 3:26'x' | 3:26'x' | dup of m06c |
| n02d-foreach-index-incr | OK | OK | - | - | - | - | NEW-IN-#3092 N2: foreach var as array index + [incr] (tcllib gen_unicode_test.tcl shape) |
| n02a-foreach-var-incr | OK | OK | - | 3:20'a' | 3:20'a' | 3:20'a' | NEW-IN-#3092 N2: foreach variable read next to a nested [incr] |
| n02b-binaryscan-incr | OK | OK | - | 3:16'hex' | 3:16'hex' | 3:16'hex' | NEW-IN-#3092 N2: binary scan variable + nested [incr] |
| n02c-regexp-set-self | OK | OK | - | 3:27'start' | 3:27'start' | 3:27'start' | NEW-IN-#3092 N2: regexp-bound var read by set start [lindex $start 0] in loop |
| n02d-foreach-toplevel | OK | OK | - | 3:22'i' | 3:22'i' | 3:22'i' | NEW-IN-#3092 N2 at global level: foreach var in a double-quoted host with [incr] (tcllib gen_unicode_test.tcl shape) |
| n02e-scan-incr | OK | OK | - | 3:16'hex' | 3:16'hex' | 3:16'hex' | NEW-IN-#3092 N2: scan variable + nested [incr] |
| n02f-set-control | OK | OK | - | - | - | - | control: set-bound variable (clear) |
| n02g-foreach-literal-control | OK | OK | - | - | - | - | control: literal foreach list (clear) |
| n03-chan-event | OK | OK | - | 4:28's' | 4:28's' | 4:28's' | NEW-IN-#3092 N3: chan event with substituted script then loop-cond read (tcllib coro_auto.tcl shape) |
