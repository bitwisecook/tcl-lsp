set l {a b c}
set i 5
trace add variable i write {[lindex $l $i]}
