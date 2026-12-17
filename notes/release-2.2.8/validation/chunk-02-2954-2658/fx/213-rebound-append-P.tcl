proc p {} {
proc append {args} {return 0}
puts [list [append x a] $x]
}
p
