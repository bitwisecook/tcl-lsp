proc p {} {
set x [gets stdin]
set i [interp create -safe]
interp eval $i "set y {$x}"
set q [interp eval $i {eval $y}]
}
p
