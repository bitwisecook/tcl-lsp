proc p {} {
    set ::x clean
    global x
    set x [gets stdin]
    socket $::x 80
}
p
