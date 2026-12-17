namespace eval lib {
    proc format args {return U} ;# D ::lib::format
    proc other args {return O} ;# D ::lib::other
    proc priv args {return P} ;# D ::lib::priv
    namespace export format other
}
proc doit {} {uplevel #0 {namespace eval n {namespace import ::lib::format}}} ;# D ::doit
doit
namespace eval n {puts [join [list S1 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]}
