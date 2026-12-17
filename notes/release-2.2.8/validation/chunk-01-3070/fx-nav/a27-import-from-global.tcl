proc helper {} {return H} ;# D ::helper
namespace eval n {proc format args {return L} ;# D ::n::format
 namespace export format}
namespace eval n2 {namespace import ::n::format
puts [join [list S1 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]
puts [join [list T2 [catch {helper} v] $v [catch {namespace origin helper} o] $o] |]}
