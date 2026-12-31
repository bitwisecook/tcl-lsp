proc p {} {
set x [gets stdin]
interp create kid; set i kid
$i eval [list set y $x]
interp eval $i {if {$y} {eval $y}}
}
p
