proc p {} {
puts [list [string length $x] [string length [set x abc]]]
}
p
