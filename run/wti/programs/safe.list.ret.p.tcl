proc p {} {
set x [gets stdin]
set i [interp create -safe]
interp eval $i [list set y $x]
eval [interp eval $i {set y}]
}
p
