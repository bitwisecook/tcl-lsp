foreach f {h} {source [file join [file dirname [info script]] $f.tcl]}
proc work {} {return 1}
reg work
rr
