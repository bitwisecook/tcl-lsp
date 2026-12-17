namespace eval p::lib {proc format args {return U} ;# D ::p::lib::format
 namespace export format}
namespace eval p {namespace import lib::format
puts [join [list S1 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]}
puts [join [list S2 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]
