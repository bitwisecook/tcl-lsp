set ys {}
foreach i {1 2 3} {
    switch -regexp -- $i {
        {^[12]$} {lappend ys $i}
        default {}
    }
}
puts [llength $ys]
