proc p {} { set d {a 1 b 2}; puts [dict unset d a]; puts $d }
p
