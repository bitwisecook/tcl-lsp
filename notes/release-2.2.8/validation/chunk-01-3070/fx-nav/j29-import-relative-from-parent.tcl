namespace eval a {namespace eval b {proc format args {return U} ;# D ::a::b::format
 namespace export format}
namespace import b::format
puts [join [list S1 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]}
puts [join [list S2 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]
