proc x {} {return RAN}
proc p {} {append s {[x]}; puts $s}
p
