proc ld f {uplevel #0 [list source $f]}
ld [file join [file dirname [info script]] h.tcl]
proc work {} {return 1}
reg work
rr
