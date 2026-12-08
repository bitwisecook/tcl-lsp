proc p {} {
    set d {a 1 b 2}
    set d {a 3}
    ::tcl::dict::with d {set a [expr {$a + 1}]}
    puts $d
    return [info exists b]
}
puts [p]
