proc p {} {
set x [gets stdin]
set i [interp create]
interp eval $i {set y abc}
$i eval {eval $y}
}
p
