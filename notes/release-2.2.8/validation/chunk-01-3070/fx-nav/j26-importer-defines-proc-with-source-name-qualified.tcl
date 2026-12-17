namespace eval lib {
    proc format args {return U} ;# D ::lib::format
    proc other args {return O} ;# D ::lib::other
    proc priv args {return P} ;# D ::lib::priv
    namespace export format other
}
namespace eval n {
namespace import ::lib::format
}
proc ::n::format args {return L2} ;# D ::n::format
namespace eval n {
puts [join [list S1 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]
}
namespace eval lib {
puts [join [list S2 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]
}
