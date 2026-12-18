set ys ""
foreach a {1 2} {
  foreach i {1 2 3} {
        switch -- $i {
            1 - 3 {
                    set ys [concat $ys [list $i]]
            }
            default {}
        }
  }
}
puts [llength $ys]
