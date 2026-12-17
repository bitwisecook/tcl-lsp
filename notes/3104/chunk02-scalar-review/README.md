# Literal output binding kind review

Pull request #3113's exact-head review at 5b9745b6d9 caught a missed W210
after a successful regexp output bound a scalar. The CLI regression at
448e2ed49a reproduces the missing warning on an array-element read.

The pinned Tcl test cases cover an earlier scalar binding, a new scalar
binding, a direct element output and the error on a conflicting whole-array
destination. Each case runs as both a qualified and an imported test.
All 40 tests passed on Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0.
