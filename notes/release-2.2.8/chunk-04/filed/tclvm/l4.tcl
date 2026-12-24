array set d {a 1}; set i a
if {[expr {$d($i)}]} {puts y}
foreach q {1} {puts [expr {$d($i)}]}
