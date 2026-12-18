proc p {} {
trace add variable x read {apply {{n1 n2 op} {upvar 1 $n1 v; set v 1}}}
puts $x
}
p
