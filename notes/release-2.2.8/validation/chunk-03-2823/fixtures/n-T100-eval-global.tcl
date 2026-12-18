proc p {} {
    set ::x clean
    global x
    set x [gets stdin]
    eval $::x
}
p
