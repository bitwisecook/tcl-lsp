proc p {} {
rename incr myincr
puts [list [myincr x] $x]
}
p
