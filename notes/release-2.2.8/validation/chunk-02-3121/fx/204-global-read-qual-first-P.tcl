proc p {} {
global g
puts [list $g [set ::g 7]]
}
p
