proc x {} {return RAN}
proc p {} {set d {}; dict set d k {[x]}; puts $d}
p
