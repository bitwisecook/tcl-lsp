namespace eval lib {
    proc format args {return U} ;# D ::lib::format
    proc other args {return O} ;# D ::lib::other
    proc priv args {return P} ;# D ::lib::priv
    namespace export format other
}
namespace import -force ::lib::format
puts "T1=[catch {::format} v]|$v|[catch {namespace origin ::format} o]|$o"
puts "T2=[catch {::lib::format} v]|$v|[catch {namespace origin ::lib::format} o]|$o"
namespace eval n {puts "S3=[catch {format %b 5} v]|$v|[catch {namespace origin format} o]|$o"}
