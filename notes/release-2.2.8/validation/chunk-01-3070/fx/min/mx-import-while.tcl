namespace eval lib {proc format args {return U}; namespace export format}
set i 0
while {$i < 1} {namespace eval n {namespace import ::lib::format}; incr i}
namespace eval n {puts [join [list S [catch {format %b 5} v] $v] |]}
