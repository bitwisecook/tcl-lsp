proc p {c} {set x [expr {$c*2}]; if {$c} {catch {set x 77}; puts $x} else {puts none}}; p 0; p 1
