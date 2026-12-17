rename ::format ::fmt_builtin
rename ::fmt_builtin ::format
puts [join [list S1 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]
