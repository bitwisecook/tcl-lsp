namespace eval lib {
    proc format args {return U} ;# D ::lib::format
    proc other args {return O} ;# D ::lib::other
    proc priv args {return P} ;# D ::lib::priv
    namespace export format other
}
namespace eval n {
namespace import ::lib::format
}
namespace eval k {puts [join [list T1 [catch {::n::format} v] $v [catch {namespace origin ::n::format} o] $o] |]
puts [join [list T2 [catch {::lib::format} v] $v [catch {namespace origin ::lib::format} o] $o] |]}
