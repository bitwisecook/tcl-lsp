proc p {} {
gets stdin a
lassign $a b
eval $b
}
p
