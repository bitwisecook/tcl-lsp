proc p {} {
    set x [gets stdin]
    file delete $x
}
p
