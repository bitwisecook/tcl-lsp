proc p {} {set x 1; puts [unset x]; set rc [catch {set x} m]; puts [list $rc $m]}
p
