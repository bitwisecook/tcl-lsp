proc p {} {
expr {$x ? [set x 1] : 0}
}
p
