proc x {} {return RAN}
proc p {} {lappend s {[x]} a\ b; puts $s}
p
