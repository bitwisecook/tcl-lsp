set code [catch {
try {error fail} on error {} {set found 1} finally {list $found}
} value]
if {$code == 0} {puts $value} else {puts stderr $value; exit 1}
