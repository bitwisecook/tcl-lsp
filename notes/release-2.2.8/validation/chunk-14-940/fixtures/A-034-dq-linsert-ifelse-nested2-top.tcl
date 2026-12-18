set ys ""
foreach a {1 2} {
  foreach i {1 2 3} {
        if {$i > 2} {
            set ys [linsert $ys end $i]
        } else {
            set other $i
        }
  }
}
puts [llength $ys]
