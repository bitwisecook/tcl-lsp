proc p {} {
puts [lmap v {1 2} {expr {$v + [set x 1] + $x}}]
}
p
