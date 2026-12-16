set code [catch {
switch $missing {default {}}
} value]
if {$code == 0} {puts $value} else {puts stderr $value; exit 1}
