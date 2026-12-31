proc p {} {
set x [gets stdin]
set i [interp create -safe]
interp eval $i {set y abc}
set q [interp eval $i {eval $y}]
}
p
