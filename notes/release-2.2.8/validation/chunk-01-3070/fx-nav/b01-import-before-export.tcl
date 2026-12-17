namespace eval lib {proc format args {return U} ;# D ::lib::format
}
namespace eval n {catch {namespace import ::lib::format}
puts [join [list S1 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]}
namespace eval lib {namespace export format}
namespace eval n {catch {namespace import ::lib::format}
puts [join [list S2 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]}
