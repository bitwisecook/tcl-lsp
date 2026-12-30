proc p {} {
if {[gets stdin a] >= 0} {eval $a}
}
p
