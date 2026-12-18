proc p {} {
    set ::x clean
    global x
    set x [gets stdin]
    interp eval {} $::x
}
p
