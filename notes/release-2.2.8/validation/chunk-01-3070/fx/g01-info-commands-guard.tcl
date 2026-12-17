namespace eval lib {
    proc format args {return U} ;# D ::lib::format
    proc other args {return O} ;# D ::lib::other
    proc priv args {return P} ;# D ::lib::priv
    namespace export format other
}
namespace eval n {
namespace import ::lib::format
if {[llength [info commands ::n::format]]} {puts "S1=[catch {format %b 5} v]|$v|[catch {namespace origin format} o]|$o"}
if {[llength [info commands ::n::nosuch]]} {puts "S2=[catch {format %b 5} v]|$v|[catch {namespace origin format} o]|$o"}
}
