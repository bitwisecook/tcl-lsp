proc p {} {
set x [gets stdin]
interp create kid; set i kid
interp eval $i [list set y $x]
interp eval $i {set y abc}
interp eval $i {if {$y} {eval $y}}
}
p
