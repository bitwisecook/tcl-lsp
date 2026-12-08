proc p {} {
    set d {a 1}
    dict set d b 2
    ::tcl::dict::update d b v {puts $v}
}
p
