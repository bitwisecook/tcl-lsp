proc p {} {
expr {[expr {[set x 1]}] + $x}
}
p
