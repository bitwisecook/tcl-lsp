proc x {} {return RAN}
proc p {} {set s {1 2}; lset s 0 {[x]}; puts $s}
p
