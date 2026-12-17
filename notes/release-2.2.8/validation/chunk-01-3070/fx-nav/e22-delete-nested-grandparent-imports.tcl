namespace eval lib {
    proc format args {return U} ;# D ::lib::format
    proc other args {return O} ;# D ::lib::other
    proc priv args {return P} ;# D ::lib::priv
    namespace export format other
}
namespace eval a::b::c {namespace import ::lib::format}
namespace eval a::b {puts [join [list S1 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]}
namespace eval a::b::c {puts [join [list S2 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]}
namespace delete ::a::b
namespace eval a::b::c {puts [join [list S3 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]}
