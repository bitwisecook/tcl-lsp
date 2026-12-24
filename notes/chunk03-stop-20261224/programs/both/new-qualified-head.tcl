namespace eval ns {}
rename incr ns::plus
proc p {} {set n 41; puts [::ns::plus n]; puts [ns::plus n 2]; puts $n}
p
