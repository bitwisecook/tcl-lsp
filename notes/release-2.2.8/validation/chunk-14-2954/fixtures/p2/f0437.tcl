proc p {} {
set l {a b c}
set s abc
set out {}
set acc {}
for {set i 0} {$i < 5} {incr i} {}
puts [incr i -4] [string index $s 1]x
}
p
