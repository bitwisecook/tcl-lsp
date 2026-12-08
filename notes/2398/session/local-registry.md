# C117. Pristine local registry command can be skipped

Sol identified a second lookup case while reviewing the #2398 candidate. The required spelling is relative and qualified. C Tcl looks up `mathop::+` from `::tcl` and runs `::tcl::mathop::+` when available.

```tcl
namespace eval ::mathop {proc + args {return SHADOW}}
namespace eval ::tcl {proc proof {} {set v [mathop::+ 40 2]; return $v}}
puts [::tcl::proof]
```

```sh
target/debug/tcl opt --profile full --dialect tcl8.6 local-registry.tcl > local-registry-8.6.opt.tcl
target/debug/tcl opt --profile full --dialect tcl9.0 local-registry.tcl > local-registry-9.0.opt.tcl
tclsh8.6 local-registry.tcl
tclsh8.6 local-registry-8.6.opt.tcl
tclsh9.0 local-registry.tcl
tclsh9.0 local-registry-9.0.opt.tcl
```

The candidate at CLI SHA-256 `5721ab0733275e314d76fbe9afe2b522f98896892c30646b51837c40715de0de` rewrote the substitution to `SHADOW`. Tcl 8.6.18 and 9.0.5 both print `42` for the original and `SHADOW` for the rewrite. Both sets exit zero with empty stderr. The original also prints `42` on Tcl 8.5.19 and 9.1.0. Tcl 8.4.20 prints `SHADOW` because the local registry command is absent in that release.

The shared source-key projection now considers a pristine local registry binding before falling through to global. The release-sensitive CLI control was written before applying that refinement. The compiler suite is in progress. The earlier full CLI run passed 121 tests through its first three harnesses and was stopped after the candidate changed. The final CLI suite is pending.
