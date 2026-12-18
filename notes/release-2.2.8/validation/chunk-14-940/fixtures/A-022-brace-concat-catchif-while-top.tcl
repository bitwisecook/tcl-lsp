set ys {}
set k 0
while {$k < 5} {
    incr k
    set i $k
    if {![catch {expr {10 / ($i - 3)}} r]} {
        set ys [concat $ys [list $i]]
    }
}
puts [llength $ys]
