namespace eval lib {proc format args {return U}; namespace export format}
foreach i {1} {namespace eval n {namespace import ::lib::format}}
namespace eval n {puts [join [list S [catch {format %b 5} v] $v] |]}
