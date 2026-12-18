set l {a b c}
set s abc
set out {}
set acc {}
for {set i 0} {$i < 5} {incr i} {}
append acc k [append i 0] "[string index $s ${i}]"
