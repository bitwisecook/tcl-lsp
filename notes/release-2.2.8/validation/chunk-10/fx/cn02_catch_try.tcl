# cancel caught by catch and by try inside the child
interp create c
interp alias c selfcancel {} interp cancel c
interp alias c selfunwind {} interp cancel -unwind c
puts [list catch [catch {c eval {
  set r [catch {selfcancel; list notreached} m o]
  list caught $r $m [dict get $o -errorcode]
}} res] $res]
puts [list try [catch {c eval {
  try { selfcancel; list notreached } on error {m o} { list trapped $m [dict get $o -errorcode] } finally { set ::fin 1 }
}} res] $res [c eval {info exists ::fin}]]
puts [list trapcancel [catch {c eval {
  try { selfcancel } trap {TCL CANCEL} {m} { list trap-cancel $m }
}} res] $res]
puts [list unwind-try [catch {c eval {
  try { selfunwind } on error {m} { list trapped $m } finally { set ::fin2 1 }
}} res] $res [c eval {info exists ::fin2}]]
puts [list after [catch {c eval {list ok}} r] $r]
