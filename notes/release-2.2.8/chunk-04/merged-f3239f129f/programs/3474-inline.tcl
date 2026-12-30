proc p {} {
gets stdin a
set b [lindex [regexp -inline {.*} $a] 0]
eval $b
}
p
