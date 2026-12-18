set l {a b c}
set i 5
regsub -all {a} {[lindex $l $i]} b r
