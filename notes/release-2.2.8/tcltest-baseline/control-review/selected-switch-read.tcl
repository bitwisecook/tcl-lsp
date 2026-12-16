set code [catch {
switch -- x x {list $found} default {set found 2}
} value]
if {$code == 0} {puts $value} else {puts stderr $value; exit 1}
