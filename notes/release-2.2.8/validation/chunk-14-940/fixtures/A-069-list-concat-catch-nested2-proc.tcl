proc run {} {
    set ys [list]
    foreach a {1 2} {
      foreach i {1 2 3} {
            catch {
                set ys [concat $ys [list $i]]
            } err
      }
    }
    return [llength $ys]
}
puts [run]
