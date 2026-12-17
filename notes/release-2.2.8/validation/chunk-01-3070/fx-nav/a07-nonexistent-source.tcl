namespace eval lib {
    proc format args {return U} ;# D ::lib::format
    proc other args {return O} ;# D ::lib::other
    proc priv args {return P} ;# D ::lib::priv
    namespace export format other
}
namespace eval n {
catch {namespace import ::lib::nosuch}
puts [join [list T1 [catch {nosuch} v] $v [catch {namespace origin nosuch} o] $o] |]
puts [join [list S2 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]
}
