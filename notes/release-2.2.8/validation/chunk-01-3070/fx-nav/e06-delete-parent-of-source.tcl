namespace eval a::lib {proc format args {return U} ;# D ::a::lib::format
 namespace export format}
namespace eval n {namespace import ::a::lib::format
puts [join [list S1 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]}
namespace delete ::a
namespace eval n {puts [join [list S2 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]}
