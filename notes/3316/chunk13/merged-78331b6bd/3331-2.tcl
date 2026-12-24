proc ret {} {return -code return R}
proc p {} {upvar #0 d d; dict update d k v {set v 35; ret; set v 6}}
set d {k 1}; p; puts $d
