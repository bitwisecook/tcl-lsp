proc p {} {
expr {max([set x 1], $x)}
}
p
