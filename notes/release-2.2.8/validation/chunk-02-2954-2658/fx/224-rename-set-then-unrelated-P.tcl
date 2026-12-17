proc p {} {
rename set myset
proc set {args} {return 7}
puts [list [myset x 1] $x]
}
p
