proc p {} {
proc q {} {upvar 1 t v; puts [list [set v 1] $t]}
q
}
p
