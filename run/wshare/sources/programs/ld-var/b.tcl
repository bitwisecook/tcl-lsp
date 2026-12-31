set cnt 3
proc ld f {uplevel #0 [list source $f]}
ld [file join [file dirname [info script]] h.tcl]
setcnt
puts $cnt
