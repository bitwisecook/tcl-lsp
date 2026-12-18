proc p {} {
    set x [gets stdin]
    regexp $x abc
}
p
