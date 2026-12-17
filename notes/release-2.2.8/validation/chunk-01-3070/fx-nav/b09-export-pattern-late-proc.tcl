namespace eval lib {namespace export f*}
namespace eval lib {proc format args {return U} ;# D ::lib::format
}
namespace eval n {
namespace import ::lib::format
puts [join [list S1 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]
}
