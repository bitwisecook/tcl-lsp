proc p {} {
puts [list [switch b {a {set x 1} default {}}] $x]
}
p
