proc p {} {
set x [gets stdin]
set i [interp create]
interp eval $i [list set w $x]
interp eval $i {set y $w}
set z [interp eval $i {set y}]
eval $z
}
p
