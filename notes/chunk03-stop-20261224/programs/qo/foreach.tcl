proc f {} {puts f; return abc}
proc g {} {puts g; return b}
proc bump {} {upvar 1 n n; append n z; return b}
proc p {} {set l [f]; foreach l $l {puts $l}; puts $l}
puts [catch p r]$r
