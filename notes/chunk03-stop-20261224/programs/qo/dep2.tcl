proc f {} {puts f; return abc}
proc g {} {puts g; return b}
proc bump {} {upvar 1 n n; append n z; return b}
proc p {} {set m [f]; set n $m; regsub [append m z] $n X n; puts $n$m}
puts [catch p r]$r
