proc p {} {
set x [gets stdin]
interp create kid; set i kid
$i eval [list set y $x]
catch {interp eval $i {eval $y}}
}
p
