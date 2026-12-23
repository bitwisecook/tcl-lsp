proc p {} {set n aaa; while {[regsub a $n b n]} {puts $n}; puts $n}
puts [catch p r]$r
