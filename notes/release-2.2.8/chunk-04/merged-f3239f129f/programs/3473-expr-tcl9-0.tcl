proc p {} {
expr {[gets stdin a] >= 0}
eval $a
}
p
