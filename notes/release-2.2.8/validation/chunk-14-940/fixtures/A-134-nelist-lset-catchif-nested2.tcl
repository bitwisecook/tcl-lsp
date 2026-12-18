set ys [list a b]
foreach a {1 2} {
  foreach i {1 2 3} {
        if {![catch {expr {10 / ($i - 3)}} r]} {
            lset ys 0 $i
        }
  }
}
puts $ys
