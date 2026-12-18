proc p {} {
set l {a b c}
set s abc
set out {}
set acc {}
set i 5
format %s [list [lindex $l ${i}]][incr i 4]
}
p
