package require tcl::chan::core
proc mk {} {
    return [::tcl::chan::core create ::OP]
}
mk
