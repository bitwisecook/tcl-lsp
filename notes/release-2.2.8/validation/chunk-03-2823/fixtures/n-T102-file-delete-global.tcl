proc p {} {
    set ::x clean
    global x
    set x [gets stdin]
    file delete $::x
}
p
