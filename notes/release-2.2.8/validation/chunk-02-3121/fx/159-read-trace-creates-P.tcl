proc p {} {
trace add variable x read {apply {args {set ::x 1}}}
puts $x
}
p
