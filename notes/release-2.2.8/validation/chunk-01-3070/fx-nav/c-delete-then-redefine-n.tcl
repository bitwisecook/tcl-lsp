namespace eval lib {
    proc format args {return U} ;# D ::lib::format
    proc other args {return O} ;# D ::lib::other
    proc priv args {return P} ;# D ::lib::priv
    namespace export format other
}
namespace eval n {
namespace import ::lib::format
}
rename ::lib::format {}
namespace eval lib {proc format args {return U3} ;# D ::lib::format}
namespace eval n {
puts [join [list S1 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]
puts [join [list T2 [catch {fmt} v] $v [catch {namespace origin fmt} o] $o] |]
puts [join [list T3 [catch {format2} v] $v [catch {namespace origin format2} o] $o] |]
}
puts [join [list S4 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]
