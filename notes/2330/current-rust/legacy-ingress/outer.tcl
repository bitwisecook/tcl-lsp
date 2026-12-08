set code [catch {source -encoding unicode wide.tcl} result options]
if {$code} {puts [list $code $result [dict get $options -errorcode] [info exists before]]} else {puts [list $code $result [info exists before]]}
