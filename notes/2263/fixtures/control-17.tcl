proc p {} {set a(k) 1; puts [array unset a]; puts [info exists a(k)]}
p
