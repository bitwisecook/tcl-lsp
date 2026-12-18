proc run {} {
    set ys [list a b]
    set k 0
    while {$k < 5} {
        incr k
        set i $k
        catch {
            set ys [concat $ys [list $i]]
        } err
    }
    return [llength $ys]
}
puts [run]
