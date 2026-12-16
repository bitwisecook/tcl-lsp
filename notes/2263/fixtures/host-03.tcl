proc p {} {set x 1; if {[unset x] eq ""} {puts $x}}
p
