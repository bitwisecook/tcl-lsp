proc p c {if {$c} {set x 0x10} else {set x 0x20}
set y [expr {$x ** 1}]
puts $y}
p 1
p 0
