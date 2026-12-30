proc p {} {
gets stdin a
set b [regsub x $a {}]
eval $b
}
p
