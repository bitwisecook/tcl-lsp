proc p {} {
proc noop {args} {}
interp alias {} set {} noop
puts [list [set x 1] $x]
}
p
