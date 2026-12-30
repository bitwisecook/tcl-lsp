proc p {} {
while {[gets stdin a] >= 0} {eval $a}
}
p
