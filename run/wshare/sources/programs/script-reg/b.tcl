set s [info script]
source [file join [file dirname $s] h.tcl]
proc work {} {return 1}
reg work
rr
