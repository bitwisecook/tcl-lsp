interp alias {} drop {} unset
proc p {} {set n 41; puts [drop n]; puts [info exists n]; puts [catch {set n}]}
p
