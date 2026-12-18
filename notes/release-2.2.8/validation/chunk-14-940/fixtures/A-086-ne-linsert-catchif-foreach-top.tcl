set ys {a b}
foreach i {1 2 3 4 5} {
    if {![catch {expr {10 / ($i - 3)}} r]} {
        set ys [linsert $ys end $i]
    }
}
puts [llength $ys]
