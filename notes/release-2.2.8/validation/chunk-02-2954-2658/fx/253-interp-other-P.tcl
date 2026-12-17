proc p {} {
interp create i
i eval {set x 1}
puts $x
}
p
