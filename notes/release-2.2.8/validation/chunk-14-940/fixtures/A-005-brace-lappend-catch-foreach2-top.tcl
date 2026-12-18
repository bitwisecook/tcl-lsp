set ys {}
foreach {i j} {1 2 3 4 5 6} {
    catch {
        lappend ys $i
    } err
}
puts [llength $ys]
