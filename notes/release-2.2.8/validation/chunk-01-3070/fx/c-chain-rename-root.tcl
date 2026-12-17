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
namespace export format
}
rename ::lib::format ::lib::fmt
namespace eval m {
puts "S1=[catch {format %b 5} v]|$v|[catch {namespace origin format} o]|$o"
puts "T2=[catch {fmt} v]|$v|[catch {namespace origin fmt} o]|$o"
}
namespace eval n {
puts "S3=[catch {format %b 5} v]|$v|[catch {namespace origin format} o]|$o"
}
