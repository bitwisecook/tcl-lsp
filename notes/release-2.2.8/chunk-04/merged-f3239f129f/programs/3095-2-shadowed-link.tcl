proc upvar args {}
proc p {} {
 set x [list puts clean]
 upvar 0 x a
 set a [gets stdin]
 eval $x
}
p
