proc p {} {
    set ::x clean
    global x
    set x [gets stdin]
    regexp $::x abc
}
p
