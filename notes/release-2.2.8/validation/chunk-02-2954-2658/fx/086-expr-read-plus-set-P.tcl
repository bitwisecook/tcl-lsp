proc p {} {
expr {$x + [set x 1]}
}
p
