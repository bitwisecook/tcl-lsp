namespace eval lib {
    proc format args {return U} ;# D ::lib::format
    proc other args {return O} ;# D ::lib::other
    proc priv args {return P} ;# D ::lib::priv
    namespace export format other
}
namespace eval lib2 {namespace import ::lib::format}
namespace delete lib
namespace eval lib2 {puts [join [list S1 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]}
