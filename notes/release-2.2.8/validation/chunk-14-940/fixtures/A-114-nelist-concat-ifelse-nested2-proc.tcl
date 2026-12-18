proc run {} {
    set ys [list a b]
    foreach a {1 2} {
      foreach i {1 2 3} {
            if {$i > 2} {
                set ys [concat $ys [list $i]]
            } else {
                set other $i
            }
      }
    }
    return [llength $ys]
}
puts [run]
