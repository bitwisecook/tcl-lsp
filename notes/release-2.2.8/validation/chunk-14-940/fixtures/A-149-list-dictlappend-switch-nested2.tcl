set ys [list]
foreach a {1 2} {
  foreach i {1 2 3} {
        switch -- $i {
            1 - 3 {
                    dict lappend ys k $i
            }
            default {}
        }
  }
}
puts [dict size $ys]
