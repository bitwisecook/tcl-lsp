set l {a b c}
set s abc
set out {}
set acc {}
set i 0
append acc {[lassign {0} i]} {[string index $s ${i}]}
