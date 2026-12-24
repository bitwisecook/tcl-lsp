proc f {} {puts f; return abc}
proc g {} {puts g; return b}
proc bump {} {upvar 1 n n; append n z; return b}
proc p {} {set a [f]; set b [g]; foreach {a b} [list $b $a] break; puts $a$b}
puts [catch p r]$r
