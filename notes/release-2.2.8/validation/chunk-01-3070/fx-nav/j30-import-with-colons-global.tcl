namespace eval lib {
    proc format args {return U} ;# D ::lib::format
    proc other args {return O} ;# D ::lib::other
    proc priv args {return P} ;# D ::lib::priv
    namespace export format other
}
namespace import -force ::lib::format
puts [join [list T1 [catch {::format} v] $v [catch {namespace origin ::format} o] $o] |]
puts [join [list T2 [catch {::lib::format} v] $v [catch {namespace origin ::lib::format} o] $o] |]
namespace eval n {puts [join [list S3 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]}
