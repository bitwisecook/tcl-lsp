if {1} {
set l {a b c}
set s abc
set out {}
set acc {}
for {set i 0} {$i < 2} {incr i} {}
append acc "[foreach i {0} {}]" "[string index $s $i]"
}
