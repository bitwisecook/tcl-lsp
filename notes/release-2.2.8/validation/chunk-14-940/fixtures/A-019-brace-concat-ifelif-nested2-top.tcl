set ys {}
foreach a {1 2} {
  foreach i {1 2 3} {
        if {$i == 1} {
            set ys [concat $ys [list $i]]
        } elseif {$i == 4} {
            set ys [concat $ys [list $i]]
        }
  }
}
puts [llength $ys]
