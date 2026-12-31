proc p {} {
set x [gets stdin]
set i [interp create -safe]
interp eval $i [list set w $x]
interp eval $i {set y $w}
interp eval $i {if {$y} {eval $y}}
}
p
