proc p {} {
gets stdin a
dict set b k $a
eval $b
}
p
