proc p {} {
puts [gets stdin a]
eval $a
}
p
