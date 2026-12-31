proc p {} {
set x [gets stdin]
set i [interp create]
$i eval [list set y $x]
interp eval $i {exec {*}$y}
}
p
