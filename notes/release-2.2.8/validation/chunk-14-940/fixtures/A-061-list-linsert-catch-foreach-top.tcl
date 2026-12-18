set ys [list]
foreach i {1 2 3 4 5} {
    catch {
        set ys [linsert $ys end $i]
    } err
}
puts [llength $ys]
