proc p {} {
gets stdin a
binary scan $a a* b
eval $b
}
p
