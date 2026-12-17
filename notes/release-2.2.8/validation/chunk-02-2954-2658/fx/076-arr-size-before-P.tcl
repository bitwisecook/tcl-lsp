proc p {} {
puts [list [array size a] [array set a {k 1}]]
}
p
