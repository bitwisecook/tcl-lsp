# #3318: TclVM 8.4 miscompile: `||`, `&&` and `?:` inside a math function evaluate the operand they should skip
proc f {n} {return [expr {int($n == 0 ? 1 : [f [expr {$n-1}]] + 1)}]}
puts [f 3]
