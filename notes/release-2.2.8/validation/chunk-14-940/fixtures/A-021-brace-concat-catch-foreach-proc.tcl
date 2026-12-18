proc run {} {
    set ys {}
    foreach i {1 2 3 4 5} {
        catch {
            set ys [concat $ys [list $i]]
        } err
    }
    return [llength $ys]
}
puts [run]
