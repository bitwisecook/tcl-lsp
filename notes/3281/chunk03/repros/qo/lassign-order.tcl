proc f {} {puts f; return abc}
proc g {} {puts g; return b}
proc bump {} {upvar 1 n n; append n z; return b}
proc p {} {set a [f]; set b [g]; foreach {b a} [list $a [g] $b] {puts $a$b}; puts $a$b}
puts [catch p r]$r
