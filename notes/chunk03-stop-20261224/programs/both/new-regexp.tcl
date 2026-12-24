interp alias {} rx {} regexp
proc p {} {set n 41; puts [rx {b} abc n]; puts $n}
p
