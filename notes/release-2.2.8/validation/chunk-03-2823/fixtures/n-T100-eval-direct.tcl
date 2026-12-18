proc p {} {
    set x [gets stdin]
    eval $x
}
p
