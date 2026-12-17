proc p {} {set r [info exists a([set a])]; puts $r}
p
