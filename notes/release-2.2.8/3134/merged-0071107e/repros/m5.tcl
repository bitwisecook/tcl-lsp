namespace eval a {variable b 0}
proc p {} {set ::a::b 3; set y $::a::b; return $y}
puts [p]
puts $::a::b
