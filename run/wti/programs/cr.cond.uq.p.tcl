proc p {} {
set x [gets stdin]
set i [interp create]
if {[string length $x]} {interp eval $i [list set y $x]}
set q [interp eval $i {eval $y}]
}
p
