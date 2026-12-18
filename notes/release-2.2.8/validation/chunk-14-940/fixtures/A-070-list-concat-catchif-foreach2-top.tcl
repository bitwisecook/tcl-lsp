set ys [list]
foreach {i j} {1 2 3 4 5 6} {
    if {![catch {expr {10 / ($i - 3)}} r]} {
        set ys [concat $ys [list $i]]
    }
}
puts [llength $ys]
