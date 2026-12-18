proc run {} {
    set ys ""
    foreach {i j} {1 2 3 4 5 6} {
        catch {
            set ys [concat $ys [list $i]]
        } err
    }
    return [llength $ys]
}
puts [run]
