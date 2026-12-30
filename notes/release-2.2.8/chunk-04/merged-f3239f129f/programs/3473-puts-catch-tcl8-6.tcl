proc p {} {
puts [catch {gets stdin a}]
eval $a
}
p
