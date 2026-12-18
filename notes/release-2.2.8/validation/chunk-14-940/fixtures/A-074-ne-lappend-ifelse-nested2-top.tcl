set ys {a b}
foreach a {1 2} {
  foreach i {1 2 3} {
        if {$i > 2} {
            lappend ys $i
        } else {
            set other $i
        }
  }
}
puts [llength $ys]
