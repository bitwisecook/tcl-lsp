proc run {} {
    set ys {a b}
    for {set k 0} {$k < 5} {incr k} {
        set i $k
        if {![catch {expr {10 / ($i - 3)}} r]} {
            lappend ys $i
        }
    }
    return [llength $ys]
}
puts [run]
