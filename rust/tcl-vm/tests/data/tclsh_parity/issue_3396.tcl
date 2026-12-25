# #3396: TclVM: `expr` accepts two adjacent `[…]` operands with no operator
proc id x {set x}
proc a {} {expr {[id 1][id 2]}}
puts [catch a m]:[lindex [split $m \n] 0]
proc a {} {expr {$::x[id 2]}}
set x 1
puts [catch a m]:[lindex [split $m \n] 0]
proc a {} {if {[id 1] [id 2]} {puts y}}
puts [catch a m]:[lindex [split $m \n] 0]
