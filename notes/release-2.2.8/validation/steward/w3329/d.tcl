proc c {} {return 1}
proc f {} {set x 3
c
puts $x}
f
