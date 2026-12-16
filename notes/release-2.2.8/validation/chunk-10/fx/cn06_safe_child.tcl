# cancel of a safe child; safe child cannot use interp cancel on itself? check
interp create -safe s
puts [list cancel [catch {interp cancel s} r] $r]
puts [list eval [catch {s eval {list ok}} r] $r]
puts [list eval2 [catch {s eval {list ok2}} r] $r]
puts [list self [catch {s eval {interp cancel}} r] $r]
puts [list self2 [catch {s eval {list afterself}} r] $r]
puts [list hidden [lsearch -inline [s hidden] interp]]
interp alias s trig {} interp cancel s via-alias
puts [list alias [catch {s eval {trig; list notreached}} r] $r]
