proc p {} {
for {} {[gets stdin a] >= 0} {} {eval $a}
}
p
