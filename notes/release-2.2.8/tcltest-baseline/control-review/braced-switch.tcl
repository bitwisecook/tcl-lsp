set code [catch {
switch -- x {x {set found 1} default {set found 2}}; list $found
} value]
if {$code == 0} {puts $value} else {puts stderr $value; exit 1}
