set ys {}
for {set k 0} {$k < 5} {incr k} {
    set i $k
    catch {
        set ys [linsert $ys end $i]
    } err
}
puts [llength $ys]
