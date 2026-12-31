proc p {} {
set x [gets stdin]
interp create kid; set i kid
catch {interp eval $i [list set y $x]}
set q [interp eval $i {eval $y}]
}
p
