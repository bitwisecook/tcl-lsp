proc p {} {
dict for {k v} [set x {a 1}] {puts [list $k $v $x]}
}
p
