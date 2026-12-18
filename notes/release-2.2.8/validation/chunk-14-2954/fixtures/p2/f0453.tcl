foreach _ {x} {
set l {a b c}
set s abc
set out {}
set acc {}
for {set i 0} {$i < 2} {incr i} {}
format %s%s "[set i]" [list [string index $s ${i}]]
}
