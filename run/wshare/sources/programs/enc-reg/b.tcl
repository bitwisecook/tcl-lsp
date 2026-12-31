source -encoding utf-8 [file join [file dirname [info script]] h.tcl]
proc work {} {return 1}
reg work
rr
