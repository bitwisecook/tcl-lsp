# interp cancel with no path cancels the current interp
interp create c
puts [list self [catch {c eval {
  set r [catch {interp cancel; list notreached} m]
  list $r $m
}} res] $res]
puts [list self-unwind [catch {c eval {
  set r [catch {interp cancel -unwind; list notreached} m]
  list $r $m
}} res] $res]
puts [list then [catch {c eval {list ok}} res] $res]
puts [list parent-self [catch {interp cancel {} psc} res] $res]
puts [list parent-next [catch {list fine} res] $res]
