proc p {} { set a(1) one; puts [unset a]; puts $a(1) }
p
