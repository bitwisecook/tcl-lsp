proc f {} {puts f; return abc}
proc g {} {puts g; return b}
proc bump {} {upvar 1 n n; append n z; return b}
proc p {} {set m abc; set n $m[f]; regsub [set m b] $n $m n; puts $n$m}
puts [catch p r]$r
