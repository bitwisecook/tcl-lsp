proc f {} {
    set ys {}
    foreach i {1 2 3} {
        if {$i % 2} {lappend ys $i}
    }
    set ys
}
proc g {} {
    foreach x [f] {puts $x}
}
g
