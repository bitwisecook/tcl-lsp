set ys [list a b]
foreach a {1 2} {
  foreach i {1 2 3} {
        catch {
            set ys [linsert $ys end $i]
        } err
  }
}
puts [llength $ys]
