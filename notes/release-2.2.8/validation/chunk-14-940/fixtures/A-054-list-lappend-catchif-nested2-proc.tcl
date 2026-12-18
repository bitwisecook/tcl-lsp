proc run {} {
    set ys [list]
    foreach a {1 2} {
      foreach i {1 2 3} {
            if {![catch {expr {10 / ($i - 3)}} r]} {
                lappend ys $i
            }
      }
    }
    return [llength $ys]
}
puts [run]
