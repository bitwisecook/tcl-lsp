proc run {} {
    set ys {a b}
    foreach a {1 2} {
      foreach i {1 2 3} {
            switch -- $i {
                1 - 3 {
                        set ys [linsert $ys end $i]
                }
                default {}
            }
      }
    }
    return [llength $ys]
}
puts [run]
