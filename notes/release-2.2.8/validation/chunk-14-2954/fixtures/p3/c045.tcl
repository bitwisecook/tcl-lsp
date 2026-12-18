set l {a b c}
set i 5
upvar 0 i j; puts {[lindex $l $j]}
