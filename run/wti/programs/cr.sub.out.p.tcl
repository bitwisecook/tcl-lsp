proc p {} {
set x [gets stdin]
set i [interp create]
$i eval [list set y $x]
set z [interp eval $i {set y}]
eval $z
}
p
