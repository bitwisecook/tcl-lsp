set ys ""
for {set k 0} {$k < 5} {incr k} {
    set i $k
    if {![catch {expr {10 / ($i - 3)}} r]} {
        set ys [linsert $ys end $i]
    }
}
puts [llength $ys]
