source [lindex $argv 0]
puts [catch {up hello} m]; puts $m
puts [catch {relay hello} m]; puts $m
