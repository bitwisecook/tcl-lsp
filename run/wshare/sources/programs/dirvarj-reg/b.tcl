set dir [file dirname [info script]]
source [file join $dir h.tcl]
proc work {} {return 1}
reg work
rr
