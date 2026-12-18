proc p {} {set a: 3; puts [expr {$a: + 1}]}
catch p r; puts $r
