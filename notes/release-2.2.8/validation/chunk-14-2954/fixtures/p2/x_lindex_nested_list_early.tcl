set l {{a b c}}
set i 5
list [set i 0] [lindex [lindex $l 0] $i]
