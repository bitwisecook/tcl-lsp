proc p {} {
set x [gets stdin]
set i [interp create -safe]
interp eval $i [list set y $x; list]
interp eval $i {exec {*}$y}
}
p
