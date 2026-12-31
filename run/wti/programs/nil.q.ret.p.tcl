proc p {} {
set x [gets stdin]
set i {}
interp eval $i "set y {$x}"
eval [interp eval $i {set y}]
}
p
