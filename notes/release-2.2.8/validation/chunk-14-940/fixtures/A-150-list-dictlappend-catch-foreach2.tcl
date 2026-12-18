set ys [list]
foreach {i j} {1 2 3 4 5 6} {
    catch {
        dict lappend ys k $i
    } err
}
puts [dict size $ys]
