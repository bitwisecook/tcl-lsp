proc run {} {
    set ys {}
    foreach a {1 2} {
      foreach c {1 2} {
        foreach i {1 2 3} {
                if {$i % 2} {
                    lappend ys $i
                }
        }
      }
    }
    return [llength $ys]
}
puts [run]
