proc p {} {
set x [gets stdin]
interp create kid; set i kid
if {[string length $x]} {interp eval $i [list set y $x]}
interp eval $i {if {$y} {eval $y}}
}
p
