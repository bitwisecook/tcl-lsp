proc p {} {
gets stdin a
append b $a
eval $b
}
p
