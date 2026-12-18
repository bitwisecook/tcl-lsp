set l {a b c}
set s abc
set out {}
proc q {l} {set i 5; return {[lindex $l $i]}}
q {a b c}
