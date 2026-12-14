proc wrapper {body} {uplevel 1 $body}
proc keep_value {body} {puts data}
source [lindex $argv 0]
