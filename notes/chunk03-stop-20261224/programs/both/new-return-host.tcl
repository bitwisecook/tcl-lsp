rename incr plus
proc p {} {set n 41; set ::g 0; return [list [plus n] $n]}
puts [p]
