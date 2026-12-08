proc p {} {
    set d {a 1}
    ::tcl::dict::unset d a
    ::tcl::dict::with d {puts $a}
}
p
