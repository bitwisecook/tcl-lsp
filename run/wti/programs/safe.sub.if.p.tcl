proc p {} {
set x [gets stdin]
set i [interp create -safe]
$i eval [list set y $x]
interp eval $i {if {$y} {eval $y}}
}
p
