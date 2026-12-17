namespace eval e {proc format args {return E} ;# D ::e::format
 proc other args {return O} ;# D ::e::other
 namespace export format other
 namespace ensemble create}
namespace eval n {namespace import ::e::format}
namespace eval n {puts [join [list S1 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]}
puts [join [list S2 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]
