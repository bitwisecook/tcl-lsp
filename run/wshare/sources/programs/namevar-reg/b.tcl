set hh h.tcl
source [file join [file dirname [info script]] $hh]
proc work {} {return 1}
reg work
rr
