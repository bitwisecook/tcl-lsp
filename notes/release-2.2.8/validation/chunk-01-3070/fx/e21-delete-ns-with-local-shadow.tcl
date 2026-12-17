namespace eval lib {
    proc format args {return U} ;# D ::lib::format
    proc other args {return O} ;# D ::lib::other
    proc priv args {return P} ;# D ::lib::priv
    namespace export format other
}
namespace eval n {proc format args {return L} ;# D ::n::format
 puts "S1=[catch {format %b 5} v]|$v|[catch {namespace origin format} o]|$o"}
namespace delete n
namespace eval n {puts "S2=[catch {format %b 5} v]|$v|[catch {namespace origin format} o]|$o"}
puts "S3=[catch {format %b 5} v]|$v|[catch {namespace origin format} o]|$o"
