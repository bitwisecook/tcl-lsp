proc f {} {puts f; return abc}
proc g {} {puts g; return b}
proc bump {} {upvar 1 n n; append n z; return b}
proc p {} {set n [f]; while {[regsub b $n X n]} {puts $n}; puts $n}
puts [catch p r]$r
