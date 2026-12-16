# active -unwind (child running) then later evals; and plain catch of unwind in a proc
interp create c
interp alias c u {} interp cancel -unwind c
puts [list 1 [catch {c eval {proc p {} {catch {u} m; return [list caught $m]}; p}} r] $r]
puts [list 2 [catch {c eval {list b}} r] $r]
puts [list 3 [catch {c eval {list c}} r] $r]
