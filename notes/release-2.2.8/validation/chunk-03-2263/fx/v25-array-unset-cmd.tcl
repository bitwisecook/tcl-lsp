proc p {} { set a(1) one; puts [array unset a]; puts [info exists a(1)]; puts $a(1) }
p
