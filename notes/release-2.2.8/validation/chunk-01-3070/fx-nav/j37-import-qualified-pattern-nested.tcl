namespace eval a::b {proc format args {return U} ;# D ::a::b::format
 namespace export format}
namespace eval x::y {namespace import ::a::b::format
puts [join [list S1 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]}
namespace delete ::a::b
namespace eval x::y {puts [join [list S2 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]}
