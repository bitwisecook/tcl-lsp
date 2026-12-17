namespace eval lib {
    proc format args {return U} ;# D ::lib::format
    proc other args {return O} ;# D ::lib::other
    proc priv args {return P} ;# D ::lib::priv
    namespace export format other
}
namespace import -force ::lib::*
puts [join [list S1 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]
puts [join [list T2 [catch {other} v] $v [catch {namespace origin other} o] $o] |]
puts [join [list T3 [catch {priv} v] $v [catch {namespace origin priv} o] $o] |]
namespace eval m {
puts [join [list S4 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]
}
