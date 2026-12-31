proc p {} {
set x [gets stdin]
set i [interp create -safe]
catch {interp eval $i [list set y $x]}
catch {interp eval $i {eval $y}}
}
p
