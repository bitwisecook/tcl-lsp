proc p {} {
set l {a b c}
set s abc
set out {}
set acc {}
for {set i 0} {$i < 5} {incr i} {}
format %s [string index $s $i]x[foreach i {0} {}]
}
p
