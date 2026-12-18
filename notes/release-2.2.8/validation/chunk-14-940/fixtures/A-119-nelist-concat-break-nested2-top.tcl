set ys [list a b]
foreach a {1 2} {
  foreach i {1 2 3} {
        if {$i > 3} break
        if {$i % 2} {
            set ys [concat $ys [list $i]]
        }
  }
}
puts [llength $ys]
