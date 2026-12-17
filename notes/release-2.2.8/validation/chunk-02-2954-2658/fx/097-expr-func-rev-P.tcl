proc p {} {
expr {max($x, [set x 1])}
}
p
