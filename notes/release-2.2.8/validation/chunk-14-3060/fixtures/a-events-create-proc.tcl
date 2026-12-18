package require tcl::chan::events
proc mk {} {
    return [::tcl::chan::events create ::OP]
}
mk
