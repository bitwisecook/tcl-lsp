namespace eval e {namespace ensemble create -map {fmt ::format}}
puts [join [list S1 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]
