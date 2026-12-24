proc p {} {
    set x 3
    set c {puts $x}
    eval $c
}
p
