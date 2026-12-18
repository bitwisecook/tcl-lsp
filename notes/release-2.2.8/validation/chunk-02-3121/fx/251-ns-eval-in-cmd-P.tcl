proc p {} {
puts [list [namespace eval ns {set x 1}] $x]
}
p
