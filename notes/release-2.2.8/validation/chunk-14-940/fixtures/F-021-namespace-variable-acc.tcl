namespace eval ns {
    variable ys {}
    proc add {} {
        variable ys
        foreach i {1 2 3} {
            if {$i % 2} {lappend ys $i}
        }
    }
}
ns::add
puts [llength $ns::ys]
