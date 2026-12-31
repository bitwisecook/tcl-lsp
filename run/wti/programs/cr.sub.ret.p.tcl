proc p {} {
set x [gets stdin]
set i [interp create]
$i eval [list set y $x]
eval [interp eval $i {set y}]
}
p
