# #3318: TclVM 8.4 miscompile: `||`, `&&` and `?:` inside a math function evaluate the operand they should skip
proc q {} {puts called; return 1}
proc p {x} {return [expr {int($x || [q])}]}
puts [p 1]
