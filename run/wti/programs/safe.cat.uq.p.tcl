proc p {} {
set x [gets stdin]
set i [interp create -safe]
catch {interp eval $i [list set y $x]}
set q [interp eval $i {eval $y}]
}
p
