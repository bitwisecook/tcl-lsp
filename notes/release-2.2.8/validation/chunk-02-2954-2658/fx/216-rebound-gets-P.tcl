proc p {} {
proc gets {args} {return 0}
puts [list [gets stdin x] $x]
}
p
