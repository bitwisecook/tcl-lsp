proc format args {return G} ;# D ::format
namespace eval lib {proc format args {return U} ;# D ::lib::format
 namespace export format}
namespace import -force ::lib::format
puts "S1=[catch {format %b 5} v]|$v|[catch {namespace origin format} o]|$o"
namespace delete lib
puts "S2=[catch {format %b 5} v]|$v|[catch {namespace origin format} o]|$o"
