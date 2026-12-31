set dir [file dirname [info script]]
source $dir/h.tcl
proc work {} {return 1}
reg work
rr
