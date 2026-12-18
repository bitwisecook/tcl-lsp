proc p {} {
set l {a b c}
set s abc
set out {}
set acc {}
for {set i 0} {$i < 2} {incr i} {}
append acc k \[string\ index\ \$s\ 5\] [scan 0 %d i]
}
p
