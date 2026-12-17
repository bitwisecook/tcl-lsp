rename ::format ::fmt_builtin
puts [join [list S1 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]
puts [join [list T2 [catch {fmt_builtin} v] $v [catch {namespace origin fmt_builtin} o] $o] |]
proc format args {return U} ;# D ::format
puts [join [list S3 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]
