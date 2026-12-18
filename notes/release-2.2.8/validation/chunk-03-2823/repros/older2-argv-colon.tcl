proc p {} {
    set x [lindex $::argv 0]
    eval $x
}
p
