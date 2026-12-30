proc p {} {
gets stdin a
puts [set b $a]
eval $b
}
p
