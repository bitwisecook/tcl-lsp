proc f {} {
    set ys {}
    foreach i {1 2 3} {
        if {[catch {expr {1 / ($i - 2)}} r]} {lappend ys err} else {lappend ys $r}
    }
    return [llength $ys]
}
puts [f]
