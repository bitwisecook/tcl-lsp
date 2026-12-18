proc p {} {
set l {a b c}
set s abc
set out {}
set acc {}
for {set i 0} {$i < 2} {incr i} {}
format %s%s [set l {a b c d e f g}] [string index $s ${i}]x
}
p
