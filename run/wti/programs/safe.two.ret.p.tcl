proc p {} {
set x [gets stdin]
set i [interp create -safe]
interp eval $i [list set w $x]
interp eval $i {set y $w}
eval [interp eval $i {set y}]
}
p
