set ys ""
set k 0
while {$k < 5} {
    incr k
    set i $k
    catch {
        set ys [linsert $ys end $i]
    } err
}
puts [llength $ys]
