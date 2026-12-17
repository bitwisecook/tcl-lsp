proc p {} {
expr {[set x 1] + $x}
}
p
