proc p {} {
set x [gets stdin]
set i [interp create]
interp eval $i [list set y $x; list]
interp eval $i $x
}
p
