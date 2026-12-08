proc show {} {
    set d {a 1}
    ::tcl::dict::with d {puts $a}
}
proc unused_control {} {
    set unused 1
    return ok
}
show
puts [unused_control]
