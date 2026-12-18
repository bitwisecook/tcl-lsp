proc run {} {
    set ys ""
    foreach a {1 2} {
      foreach i {1 2 3} {
            if {$i > 3} break
            if {$i % 2} {
                set ys [linsert $ys end $i]
            }
      }
    }
    return [llength $ys]
}
puts [run]
