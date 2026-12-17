namespace eval lib {
    proc format args {return U} ;# D ::lib::format
    proc other args {return O} ;# D ::lib::other
    proc priv args {return P} ;# D ::lib::priv
    namespace export format other
}
namespace eval n {
namespace import ::lib::format
}
rename ::n::format ::n::fmt
puts [join [list T1 [catch {::n::fmt} v] $v [catch {namespace origin ::n::fmt} o] $o] |]
puts [join [list T2 [catch {::n::format} v] $v [catch {namespace origin ::n::format} o] $o] |]
namespace eval n {
puts [join [list T3 [catch {fmt} v] $v [catch {namespace origin fmt} o] $o] |]
puts [join [list S4 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]
}
