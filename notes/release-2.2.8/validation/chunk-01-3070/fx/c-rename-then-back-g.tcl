namespace eval lib {
    proc format args {return U} ;# D ::lib::format
    proc other args {return O} ;# D ::lib::other
    proc priv args {return P} ;# D ::lib::priv
    namespace export format other
}
namespace import -force ::lib::format
rename ::lib::format ::lib::fmt
rename ::lib::fmt ::lib::format
puts "S1=[catch {format %b 5} v]|$v|[catch {namespace origin format} o]|$o"
namespace eval m {
puts "S2=[catch {format %b 5} v]|$v|[catch {namespace origin format} o]|$o"
}
