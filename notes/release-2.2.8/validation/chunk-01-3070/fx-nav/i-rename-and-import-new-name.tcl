namespace eval lib {
    proc format args {return U} ;# D ::lib::format
    proc other args {return O} ;# D ::lib::other
    proc priv args {return P} ;# D ::lib::priv
    namespace export format other
}
rename ::lib::format ::lib::fmt
namespace eval lib {namespace export fmt}
namespace eval n {namespace import ::lib::fmt
puts [join [list T1 [catch {fmt} v] $v [catch {namespace origin fmt} o] $o] |]
puts [join [list S2 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]}
puts [join [list T3 [catch {::n::fmt} v] $v [catch {namespace origin ::n::fmt} o] $o] |]
