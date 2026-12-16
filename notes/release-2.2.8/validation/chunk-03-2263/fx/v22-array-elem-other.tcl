proc p {} { set a(1) one; set a(2) two; puts [unset a(1)]; puts $a(2) }
p
