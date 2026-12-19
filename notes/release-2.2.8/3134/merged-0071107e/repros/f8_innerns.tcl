namespace eval a {variable b 0; proc p {} {set c::d 3; return}; namespace eval c {variable d 0}}
a::p
puts [set a::c::d]
