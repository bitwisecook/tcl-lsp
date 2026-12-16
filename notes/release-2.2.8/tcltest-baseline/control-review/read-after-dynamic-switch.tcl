set code [catch {
set selector a; switch $selector {default {}}; list $missing
} value]
if {$code == 0} {puts $value} else {puts stderr $value; exit 1}
