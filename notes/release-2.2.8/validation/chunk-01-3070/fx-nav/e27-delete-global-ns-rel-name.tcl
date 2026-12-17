namespace eval n {proc format args {return L} ;# D ::n::format
}
namespace eval m {catch {namespace delete n}}
namespace eval n {puts [join [list S1 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]}
