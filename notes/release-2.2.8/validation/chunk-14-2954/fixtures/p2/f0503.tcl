proc p {} {
set l {a b c}
set s abc
set out {}
set acc {}
set i 5
list [string index $s ${i}][append i 0]
}
p
