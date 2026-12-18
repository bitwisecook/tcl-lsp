proc run {} {
    set ys ""
    foreach {i j} {1 2 3 4 5 6} {
        if {![catch {expr {10 / ($i - 3)}} r]} {
            lappend ys $i
        }
    }
    return [llength $ys]
}
puts [run]
