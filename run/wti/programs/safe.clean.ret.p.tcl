proc p {} {
set x [gets stdin]
set i [interp create -safe]
interp eval $i {set y abc}
eval [interp eval $i {set y}]
}
p
