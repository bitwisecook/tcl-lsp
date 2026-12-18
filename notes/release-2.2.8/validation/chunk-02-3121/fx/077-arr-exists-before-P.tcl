proc p {} {
puts [list [array exists a] [array set a {k 1}]]
}
p
