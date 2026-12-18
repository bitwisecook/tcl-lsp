proc p {} {
interp alias {} set {} ::tcl::mathop::+
puts [list [set 1 1] $x]
}
p
