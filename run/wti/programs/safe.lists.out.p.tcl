proc p {} {
set x [gets stdin]
set i [interp create -safe]
interp eval $i [list set y $x; list]
set z [interp eval $i {set y}]
eval $z
}
p
