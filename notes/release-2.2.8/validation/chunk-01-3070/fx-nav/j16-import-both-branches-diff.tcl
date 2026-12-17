namespace eval lib {
    proc format args {return U} ;# D ::lib::format
    proc other args {return O} ;# D ::lib::other
    proc priv args {return P} ;# D ::lib::priv
    namespace export format other
}
namespace eval lib2 {proc format args {return U2} ;# D ::lib2::format
 namespace export format}
set c [expr {[clock seconds] > 0}]
namespace eval n {if {$c} {namespace import ::lib::format} else {namespace import ::lib2::format}
puts [join [list S1 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]}
