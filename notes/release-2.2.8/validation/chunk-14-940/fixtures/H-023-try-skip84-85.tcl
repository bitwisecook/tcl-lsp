proc f {} {
    set ys {}
    foreach i {1 2 3} {
        try {
            if {$i == 2} {error x}
            lappend ys $i
        } on error {} {
            lappend ys err
        }
    }
    return [llength $ys]
}
puts [f]
