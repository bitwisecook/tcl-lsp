proc format2 args {return G} ;# D ::format2
namespace export format2
namespace eval n {namespace import ::format2
puts [join [list T1 [catch {format2} v] $v [catch {namespace origin format2} o] $o] |]
puts [join [list S2 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]}
