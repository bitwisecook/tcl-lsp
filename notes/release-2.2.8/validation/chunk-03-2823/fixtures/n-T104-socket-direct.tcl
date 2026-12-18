proc p {} {
    set x [gets stdin]
    socket $x 80
}
p
