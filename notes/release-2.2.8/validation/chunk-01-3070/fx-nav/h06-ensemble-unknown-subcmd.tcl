namespace eval e {proc format args {return E} ;# D ::e::format
 namespace export format
 namespace ensemble create}
catch {e nosuch}
puts [join [list S1 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]
