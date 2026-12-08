proc p {} {
    set d {a 1}
    ::tcl::dict::with \d {puts $a}
    return $d
}
puts [p]
