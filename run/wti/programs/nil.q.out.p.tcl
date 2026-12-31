proc p {} {
set x [gets stdin]
set i {}
interp eval $i "set y {$x}"
set z [interp eval $i {set y}]
eval $z
}
p
