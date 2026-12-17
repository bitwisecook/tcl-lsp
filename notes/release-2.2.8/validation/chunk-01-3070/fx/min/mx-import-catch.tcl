namespace eval lib {proc format args {return U}; namespace export format}
catch {namespace eval n {namespace import ::lib::format}}
namespace eval n {puts [join [list S [catch {format %b 5} v] $v] |]}
