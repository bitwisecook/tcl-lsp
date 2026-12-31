proc p {} {
set x [gets stdin]
set i [interp create -safe]
interp eval $i [list set y $x; list]
$i eval {eval $y}
}
p
