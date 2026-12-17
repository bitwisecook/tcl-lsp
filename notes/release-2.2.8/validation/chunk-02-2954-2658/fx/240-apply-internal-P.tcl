proc p {} {
apply {{} {puts [list [set x 1] $x]}}
}
p
