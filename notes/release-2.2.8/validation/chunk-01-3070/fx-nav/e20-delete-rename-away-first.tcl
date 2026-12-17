namespace eval lib {
    proc format args {return U} ;# D ::lib::format
    proc other args {return O} ;# D ::lib::other
    proc priv args {return P} ;# D ::lib::priv
    namespace export format other
}
namespace eval n {
namespace import ::lib::format
}
rename ::lib::format ::fmtkeep
namespace delete lib
namespace eval n {
puts [join [list S1 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]
}
puts [join [list T2 [catch {fmtkeep} v] $v [catch {namespace origin fmtkeep} o] $o] |]
