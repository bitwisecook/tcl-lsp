proc p {} {
    set x [gets stdin]
    interp eval {} $x
}
p
