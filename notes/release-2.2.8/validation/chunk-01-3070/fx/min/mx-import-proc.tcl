namespace eval lib {proc format args {return U}; namespace export format}
proc go {} {namespace eval n {namespace import ::lib::format}}
go
namespace eval n {puts [join [list S [catch {format %b 5} v] $v] |]}
