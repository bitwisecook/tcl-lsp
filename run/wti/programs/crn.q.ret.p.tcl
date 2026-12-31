proc p {} {
set x [gets stdin]
interp create kid; set i kid
interp eval $i "set y {$x}"
eval [interp eval $i {set y}]
}
p
