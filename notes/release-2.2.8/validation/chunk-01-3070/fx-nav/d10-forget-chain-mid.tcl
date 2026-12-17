namespace eval lib {
    proc format args {return U} ;# D ::lib::format
    proc other args {return O} ;# D ::lib::other
    proc priv args {return P} ;# D ::lib::priv
    namespace export format other
}
namespace eval n {
namespace import ::lib::format
namespace export format
}
namespace eval m {
namespace import ::n::format
}
namespace eval n {
namespace forget ::lib::format
}
namespace eval m {
puts [join [list S1 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]
}
namespace eval n {
puts [join [list S2 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]
}
