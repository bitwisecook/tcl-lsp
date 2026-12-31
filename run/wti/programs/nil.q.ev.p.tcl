proc p {} {
set x [gets stdin]
set i {}
interp eval $i "set y {$x}"
interp eval $i {eval $y}
}
p
