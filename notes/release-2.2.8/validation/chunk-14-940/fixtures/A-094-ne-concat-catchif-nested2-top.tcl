set ys {a b}
foreach a {1 2} {
  foreach i {1 2 3} {
        if {![catch {expr {10 / ($i - 3)}} r]} {
            set ys [concat $ys [list $i]]
        }
  }
}
puts [llength $ys]
