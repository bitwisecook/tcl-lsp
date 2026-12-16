proc p {} { set x 1; set rc [catch {puts [unset x]}]; puts rc=$rc; puts $x }
p
