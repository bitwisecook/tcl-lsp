proc p {} {set n {a 1}; catch {array set n $n}; puts $n}
puts [catch p r]$r
