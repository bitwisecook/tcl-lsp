set ys {a b}
foreach a {1 2} {
  foreach i {1 2 3} {
        switch -- $i {
            1 - 3 {
                    lset ys 0 $i
            }
            default {}
        }
  }
}
puts $ys
