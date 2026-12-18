proc f {} {
    global ys
    foreach i {1 2 3} {
        if {$i % 2} {lappend ys $i} else {append ys x}
    }
}
set ys {}
f
