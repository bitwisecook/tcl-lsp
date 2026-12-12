# C199 a rebound typed update can still be eliminated

The [group 8 witnesses](../../2408/group8) are `m1.tcl`, `m2.tcl`, `r3.tcl`, and `r7.tcl`. The reproduced area was the optimizer's shared dead-store and transitive-elimination proof. The issue worktree starts on `rust` at `029a79b06`. A fresh product build is queued behind C211's use of the shared target.

The original programs agree across Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5, and 9.1.0. `m1` prints `side`, `side`, and `done` on separate lines. `m2` prints `side`. `r3` prints `7`. `r7` exits 1 with no stdout and a wrong-arity error from `bump x` after the alias has rebound it. Run the four programs directly with each reference shell and capture stdout, stderr, and exit status before comparing the published rewrite.

The builtin dead-store control prints `done` on all five shells.

```tcl
proc go {} {set y 0; incr y; return}
go
puts done
```

The namespace-shadow variant prints `side` and `done` on all five shells.

```tcl
namespace eval ns {
    proc incr {args} {puts side; return 0}
    proc go {} {set y 0; incr y; return}
}
ns::go
puts done
```
