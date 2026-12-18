set ys {a b}
foreach {i j} {1 2 3 4 5 6} {
    catch {
        set ys [linsert $ys end $i]
    } err
}
puts [llength $ys]
