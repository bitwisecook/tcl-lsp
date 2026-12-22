rename lappend push
proc p {} {set n a; puts [push n b]; puts $n}
p
