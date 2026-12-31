proc p {} {
set x [gets stdin]
set i [interp create]
$i eval [list set y $x]
$i eval {eval $y}
}
p
