proc f {} {puts f; return abc}
proc g {} {puts g; return b}
proc bump {} {upvar 1 n n; append n z; return b}
proc p {} {set n [f]; if {[catch {foreach {n q} [list $n [error x]] break}]} {puts $n}}
puts [catch p r]$r
