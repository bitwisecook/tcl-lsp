if {[info commands go] eq ""} {source [file join [file dirname [info script]] h.tcl]}
proc work {} {return 1}
reg work
rr
