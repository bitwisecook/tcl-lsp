namespace eval a {namespace eval c {variable d 0}}
proc p {} {set a::c::d 3; return}
p
puts [set a::c::d]
