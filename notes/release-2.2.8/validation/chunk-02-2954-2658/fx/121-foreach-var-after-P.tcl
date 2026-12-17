proc p {} {
foreach {a b} {1 2} {}
puts [list $a $b]
}
p
