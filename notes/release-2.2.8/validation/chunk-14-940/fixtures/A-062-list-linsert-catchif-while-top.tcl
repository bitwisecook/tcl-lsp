set ys [list]
set k 0
while {$k < 5} {
    incr k
    set i $k
    if {![catch {expr {10 / ($i - 3)}} r]} {
        set ys [linsert $ys end $i]
    }
}
puts [llength $ys]
