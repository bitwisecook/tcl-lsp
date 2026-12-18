set ys {}
foreach a {1 2} {
  foreach i {1 2 3} {
        if {![catch {expr {10 / ($i - 3)}} r]} {
            set ys [linsert $ys end $i]
        }
  }
}
puts [llength $ys]
