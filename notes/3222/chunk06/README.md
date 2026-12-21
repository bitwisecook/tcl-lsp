# Independent native controls for #3222

The 50 paired rows compare variable and literal increment operands against
Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. Each row records stdout,
stderr, exit status and the result through source for both forms.

Four pairs differ. Tcl 9.0.5 and Tcl 9.1.0 both widen a local scalar
with the variable operand at signed 64-bit maximum plus one and
signed 64-bit minimum minus one. The corresponding literal operand wraps.
The local array-element cases, both in-range edges and ordinary inputs
agree in every pair. The older Tcl pins agree for all cases in the matrix.

This is a native oracle receipt. Product reproductions, regression tests
and the fix are owned by chunk 04 under Q00.28.
