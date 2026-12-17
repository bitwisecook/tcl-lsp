interp alias {} ::lib::format {} ::format
namespace eval lib {namespace export format}
namespace eval n {namespace import ::lib::format
puts [join [list S1 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]}
