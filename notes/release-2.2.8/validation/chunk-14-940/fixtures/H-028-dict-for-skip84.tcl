set ys {}
set d [dict create a 1 b 2]
dict for {k v} $d {
    if {$v > 1} {lappend ys $k}
}
puts [llength $ys]
