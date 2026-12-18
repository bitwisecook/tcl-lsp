set n 0
while {$n < 1} {
incr n
set l {a b c}
set s abc
set out {}
set acc {}
set i 1
lappend out {[scan 5 %d i]} {*}[string index $s $i]
}
