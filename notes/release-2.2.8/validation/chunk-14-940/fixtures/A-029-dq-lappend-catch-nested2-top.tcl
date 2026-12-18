set ys ""
foreach a {1 2} {
  foreach i {1 2 3} {
        catch {
            lappend ys $i
        } err
  }
}
puts [llength $ys]
