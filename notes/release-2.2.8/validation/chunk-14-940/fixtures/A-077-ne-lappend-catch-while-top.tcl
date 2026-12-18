set ys {a b}
set k 0
while {$k < 5} {
    incr k
    set i $k
    catch {
        lappend ys $i
    } err
}
puts [llength $ys]
