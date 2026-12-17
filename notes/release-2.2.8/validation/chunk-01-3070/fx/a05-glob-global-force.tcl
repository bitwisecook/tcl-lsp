namespace eval lib {
    proc format args {return U} ;# D ::lib::format
    proc other args {return O} ;# D ::lib::other
    proc priv args {return P} ;# D ::lib::priv
    namespace export format other
}
namespace import -force ::lib::*
puts "S1=[catch {format %b 5} v]|$v|[catch {namespace origin format} o]|$o"
puts "T2=[catch {other} v]|$v|[catch {namespace origin other} o]|$o"
puts "T3=[catch {priv} v]|$v|[catch {namespace origin priv} o]|$o"
namespace eval m {
puts "S4=[catch {format %b 5} v]|$v|[catch {namespace origin format} o]|$o"
}
