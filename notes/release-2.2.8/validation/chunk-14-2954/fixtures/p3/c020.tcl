set l {a b c}
set i 5
lreplace {a b} 0 0 {[lindex $l $i]}
