proc p {} {
expr {[set x 1] ? $x : 0}
}
p
