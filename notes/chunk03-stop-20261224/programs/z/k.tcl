set c {proc q {} {set x 3; puts $x; set y [expr {$x + 1}]; puts $y}}
eval $c
q
