puts [list source-entered $label [info script]]
info script "$label-child"
yield "$label-wait"
puts [list source-resumed $label [info script]]
if {$fail} {error "$label-witness"}
return "$label-done"
