proc p {} {
set l {a b c}
set s abc
set out {}
set acc {}
set i 5
puts [string index $s $i][set l {a b c d e f g}]
}
p
