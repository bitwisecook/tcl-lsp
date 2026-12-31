proc p {} {
set x [gets stdin]
interp create kid; set i kid
if {[string length $x]} {interp eval $i [list set y $x]}
set z [interp eval $i {set y}]
eval $z
}
p
