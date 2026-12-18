set ys [list a b]
for {set k 0} {$k < 5} {incr k} {
    set i $k
    catch {
        lset ys 0 $i
    } err
}
puts $ys
