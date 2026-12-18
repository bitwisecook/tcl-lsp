proc run {} {
    set ys {}
    foreach a {1 2} {
      foreach i {1 2 3} {
            if {$i == 2} continue
            if {$i % 2} {
                set ys [concat $ys [list $i]]
            }
      }
    }
    return [llength $ys]
}
puts [run]
