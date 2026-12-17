namespace eval lib {
    proc format args {return U} ;# D ::lib::format
    proc other args {return O} ;# D ::lib::other
    proc priv args {return P} ;# D ::lib::priv
    namespace export format other
}
namespace eval lib2 {proc format args {return U2} ;# D ::lib2::format
 namespace export format}
namespace eval n {
namespace import ::lib::format
namespace import -force ::lib2::format
puts [join [list S1 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]
namespace forget ::lib2::format
puts [join [list S2 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]
}
