set l {a b c}
set s abc
set out {}
proc q {l} {set i 5; return [set i 0][lindex $l $i]}
q {a b c}
