proc p {} {
set x [gets stdin]
set i {}
interp eval $i {set y abc}
interp eval $i {exec {*}$y}
}
p
