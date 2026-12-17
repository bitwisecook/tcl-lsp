namespace eval lib {
    proc format args {return U} ;# D ::lib::format
    proc other args {return O} ;# D ::lib::other
    proc priv args {return P} ;# D ::lib::priv
    namespace export format other
}
namespace eval lib {namespace export -clear other}
namespace eval n {
catch {namespace import ::lib::format}
puts [join [list S1 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]
catch {namespace import ::lib::other}
puts [join [list T2 [catch {other} v] $v [catch {namespace origin other} o] $o] |]
}
