set code [catch {
foreach item {1 2} {set found $item; continue}; list $found
} value]
if {$code == 0} {puts $value} else {puts stderr $value; exit 1}
