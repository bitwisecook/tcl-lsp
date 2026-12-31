proc p {} {
set x [gets stdin]
interp create kid; set i kid
interp eval $i [list set y $x; list]
set z [interp eval $i {set y}]
eval $z
}
p
