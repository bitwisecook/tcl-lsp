proc f {} {puts [info frame -1]}
foreach x 1 {f}
catch {f}
if 1 {f}
proc p {} {catch {eval {f}}; if {[catch {f}]} {f} else {f}}
p
switch b {1 {} default {f}}
catch {switch b {1 {} default {error e}}}; puts $::errorInfo
