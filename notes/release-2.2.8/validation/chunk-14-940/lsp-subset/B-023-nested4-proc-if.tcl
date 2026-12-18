proc run {} {
    set ys {}
    foreach a {1 2} {
      for {set c 0} {$c < 2} {incr c} {
        set d 0
        while {$d < 2} {
          incr d
          foreach i {1 2 3} {
                    if {$i % 2} {
                        lappend ys $i
                    }
          }
        }
      }
    }
    return [llength $ys]
}
puts [run]
