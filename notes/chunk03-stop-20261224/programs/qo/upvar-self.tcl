proc f {} {puts f; return abc}
proc g {} {puts g; return b}
proc bump {} {upvar 1 n n; append n z; return b}
proc p {} {set v [f]; upvar #0 $v v2; set v2 3; puts $v2}
puts [catch p r]$r
