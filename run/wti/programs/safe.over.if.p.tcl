proc p {} {
set x [gets stdin]
set i [interp create -safe]
interp eval $i [list set y $x]
interp eval $i {set y abc}
interp eval $i {if {$y} {eval $y}}
}
p
