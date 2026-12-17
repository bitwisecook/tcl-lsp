oo::class create C {method m {} {return 1}}
namespace eval n {proc format args {return L} ;# D ::n::format
 namespace export format}
namespace eval k {namespace import ::n::format
puts [join [list S1 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]}
