proc p {} {
set x [gets stdin]
set i [interp create]
interp eval $i "set y {$x}"
interp eval $i {exec {*}$y}
}
p
