set g 1
proc p {} {namespace upvar :: g ns::x}
puts [catch p m]:$m
proc q {} {global a(b)}
puts [catch q m]:$m
