proc f {} {puts f; return abc}
proc g {} {puts g; return b}
proc bump {} {upvar 1 n n; append n z; return b}
proc p {} {set v [f]; upvar #0 $v w; set w 3; puts $v$w}
puts [catch p r]$r
