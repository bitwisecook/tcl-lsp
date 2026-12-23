proc p {} {set n /nofile; catch {file stat $n n}; puts $n}
puts [catch p r]$r
