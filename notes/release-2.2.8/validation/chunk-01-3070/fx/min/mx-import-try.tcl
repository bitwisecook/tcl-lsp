namespace eval lib {proc format args {return U}; namespace export format}
try {namespace eval n {namespace import ::lib::format}} on error {} {}
namespace eval n {puts [join [list S [catch {format %b 5} v] $v] |]}
