proc p {} {
gets stdin a
foreach b [list $a] {}
eval $b
}
p
