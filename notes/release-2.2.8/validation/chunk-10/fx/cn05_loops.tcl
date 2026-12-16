# cancel inside while and foreach loops in the child (via alias at iteration 3)
interp create c
proc trigger {i} { if {$i == 3} { interp cancel c stop-at-3 } }
interp alias c trigger {} trigger
puts [list while [catch {c eval {
  set i 0; set seen {}
  while {1} { incr i; trigger $i; lappend seen $i; if {$i > 10} break }
  set seen
}} r] $r [c eval {set seen}]]
puts [list foreach [catch {c eval {
  set seen {}
  foreach i {1 2 3 4 5 6} { trigger $i; lappend seen $i }
  set seen
}} r] $r [c eval {set seen}]]
puts [list proc-loop [catch {c eval {
  proc loop {} { set s {}; for {set i 1} {$i < 8} {incr i} { trigger $i; catch {lappend s $i} } ; return $s }
  loop
}} r] $r]
