proc p {} {
set x [gets stdin]
interp create kid; set i kid
interp eval $i [list set w $x]
interp eval $i {set y $w}
eval [interp eval $i {set y}]
}
p
