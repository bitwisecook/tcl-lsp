proc p {} {
set x 1
trace add variable x unset {apply {args {set ::x 2}}}
unset x
puts $x
}
p
