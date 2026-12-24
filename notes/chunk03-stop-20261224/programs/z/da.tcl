proc p {} {
    set c {puts $zz; set q [expr $zz + 1]}
    eval $c
}
p
