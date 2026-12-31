proc p {} {
set x [gets stdin]
set i [interp create]
interp eval $i [list set y $x]
catch {interp eval $i {eval $y}}
}
p
