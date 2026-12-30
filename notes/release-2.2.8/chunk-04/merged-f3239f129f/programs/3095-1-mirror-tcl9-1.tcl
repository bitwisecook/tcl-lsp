proc p {} {
set x [gets stdin]
upvar 0 x y
set y {puts clean}
eval $x
}
p
