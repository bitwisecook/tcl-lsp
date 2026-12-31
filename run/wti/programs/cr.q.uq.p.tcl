proc p {} {
set x [gets stdin]
set i [interp create]
interp eval $i "set y {$x}"
set q [interp eval $i {eval $y}]
}
p
