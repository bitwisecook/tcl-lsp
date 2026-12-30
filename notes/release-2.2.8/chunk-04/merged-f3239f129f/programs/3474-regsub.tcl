proc p {} {
gets stdin a
regsub x $a {} b
eval $b
}
p
