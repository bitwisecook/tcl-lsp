proc p {} {
    eval [list puts $zz]
    eval [list set zz 1]
    eval [list puts a b c d e f]
}
p
