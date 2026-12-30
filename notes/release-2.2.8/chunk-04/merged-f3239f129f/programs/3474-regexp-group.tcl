proc p {} {
gets stdin a
regexp -- {(.*)} $a -> b
eval $b
}
p
