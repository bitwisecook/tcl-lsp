proc p {} {
set x [gets stdin]
set i [interp create -safe]
catch {interp eval $i [list set y $x]}
interp eval $i {if {$y} {eval $y}}
}
p
