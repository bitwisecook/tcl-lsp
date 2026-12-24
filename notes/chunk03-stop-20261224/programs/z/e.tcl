proc p {} {
    set c {set x 3; puts $x; set z [expr {1 + 2}]; puts $z}
    eval $c
}
p
