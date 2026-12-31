proc p {} {
set x [gets stdin]
set i [interp create -safe]
if {[string length $x]} {interp eval $i [list set y $x]}
eval [interp eval $i {set y}]
}
p
