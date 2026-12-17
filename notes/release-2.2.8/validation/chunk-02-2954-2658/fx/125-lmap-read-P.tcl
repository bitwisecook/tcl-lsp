proc p {} {
puts [lmap v {1 2} {expr {$v + $x}}]
}
p
