namespace eval lib {proc format args {return U}; namespace export format}
namespace eval n {namespace import ::lib::format}
try {namespace delete ::lib} on error {} {}
namespace eval n {puts [join [list S [catch {format %b 5} v] $v] |]}
