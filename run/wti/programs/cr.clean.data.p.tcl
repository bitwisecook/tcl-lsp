proc p {} {
set x [gets stdin]
set i [interp create]
interp eval $i {set y abc}
interp eval $i $x
}
p
