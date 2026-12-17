namespace eval lib {
    proc format args {return U} ;# D ::lib::format
    proc other args {return O} ;# D ::lib::other
    proc priv args {return P} ;# D ::lib::priv
    namespace export format other
}
namespace import -force ::lib::*
puts [join [list T1 [catch {priv} v] $v [catch {namespace origin priv} o] $o] |]
puts [join [list T2 [catch {other} v] $v [catch {namespace origin other} o] $o] |]
