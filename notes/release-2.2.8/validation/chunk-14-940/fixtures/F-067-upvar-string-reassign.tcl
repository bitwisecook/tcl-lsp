proc f {var} {
    upvar 1 $var ys
    foreach i {1 2 3} {
        if {$i % 2} {lappend ys $i}
        set ys "$ys;"
    }
}
set acc {}
f acc
