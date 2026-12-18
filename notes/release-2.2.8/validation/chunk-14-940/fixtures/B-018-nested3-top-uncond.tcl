set ys {}
foreach a {1 2} {
  foreach c {1 2} {
    foreach i {1 2 3} {
            lappend ys $i
    }
  }
}
puts [llength $ys]
