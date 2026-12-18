set ys [list a b]
foreach i {1 2 3 4 5} {
    catch {
        lappend ys $i
    } err
}
puts [llength $ys]
