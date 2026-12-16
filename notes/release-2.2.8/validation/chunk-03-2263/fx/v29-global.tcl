set g 1
proc p {} { global g; puts [unset g]; puts $g }
p
