if {1} {
set l {a b c}
set s abc
set out {}
set acc {}
for {set i 0} {$i < 5} {incr i} {}
format %s%s "[lassign {0} i]" "x [string index $s 1]"
}
