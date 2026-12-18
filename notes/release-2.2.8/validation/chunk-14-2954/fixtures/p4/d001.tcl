set l {a b c}
set i 5
proc myp {a} {}; myp {[lindex $l $i]}
