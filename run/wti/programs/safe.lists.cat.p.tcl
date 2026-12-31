proc p {} {
set x [gets stdin]
set i [interp create -safe]
interp eval $i [list set y $x; list]
catch {interp eval $i {eval $y}}
}
p
