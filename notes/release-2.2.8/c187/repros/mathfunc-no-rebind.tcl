proc f {} {set y 1; set z [expr {abs(-1)}]; return [list $y $z]}
puts [f]
