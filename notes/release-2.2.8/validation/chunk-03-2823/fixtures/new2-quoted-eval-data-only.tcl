proc p {} {
    set x clean
    upvar 0 x y
    set y [gets stdin]
    eval "puts $x"
}
p
