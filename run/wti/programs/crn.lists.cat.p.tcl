proc p {} {
set x [gets stdin]
interp create kid; set i kid
interp eval $i [list set y $x; list]
catch {interp eval $i {eval $y}}
}
p
