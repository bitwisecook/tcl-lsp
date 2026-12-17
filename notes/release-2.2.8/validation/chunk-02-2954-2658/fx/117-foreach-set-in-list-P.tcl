proc p {} {
foreach v [set l {1 2}] {puts [list $v $l]}
}
p
