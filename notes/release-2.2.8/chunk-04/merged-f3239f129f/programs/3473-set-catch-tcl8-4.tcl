proc p {} {
set r [catch {gets stdin a}]
eval $a
}
p
