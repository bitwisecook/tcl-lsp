proc run {} {
    set ys {a b}
    for {set k 0} {$k < 5} {incr k} {
        set i $k
        catch {
            set ys [concat $ys [list $i]]
        } err
    }
    return [llength $ys]
}
puts [run]
