set ys {a b}
foreach a {1 2} {
  foreach i {1 2 3} {
        if {$i > 3} break
        if {$i % 2} {
            lappend ys $i
        }
  }
}
puts [llength $ys]
