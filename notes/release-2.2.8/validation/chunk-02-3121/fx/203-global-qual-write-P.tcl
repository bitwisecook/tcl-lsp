proc p {} {
global g
puts [list [set ::g 7] $g]
}
p
