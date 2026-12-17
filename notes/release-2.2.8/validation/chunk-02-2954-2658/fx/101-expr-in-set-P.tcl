proc p {} {
set r [expr {[set x 1] + $x}]
}
p
