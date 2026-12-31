proc p {} {
set x [gets stdin]
interp create kid; set i kid
interp eval $i [list set w $x]
interp eval $i {set y $w}
interp eval $i {if {$y} {eval $y}}
}
p
