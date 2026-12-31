proc p {} {
set x [gets stdin]
set i [interp create]
$i eval [list set y $x]
set q [interp eval $i {eval $y}]
}
p
