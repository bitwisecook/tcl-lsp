proc p {} {
set x [gets stdin]
set i [interp create -safe]
$i eval [list set y $x]
catch {interp eval $i {eval $y}}
}
p
