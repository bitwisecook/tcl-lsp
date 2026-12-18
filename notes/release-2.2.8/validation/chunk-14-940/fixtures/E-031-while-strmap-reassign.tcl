set ys {}
set k 0
while {$k < 3} {
    incr k
    if {$k % 2} {lappend ys $k}
    set ys [string map {1 one} $ys]
}
puts $ys
