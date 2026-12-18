proc run {} {
    set ys [list a b]
    foreach a {1 2} {
      foreach i {1 2 3} {
            if {$i == 1} {
                lappend ys $i
            } elseif {$i == 4} {
                lappend ys $i
            }
      }
    }
    return [llength $ys]
}
puts [run]
