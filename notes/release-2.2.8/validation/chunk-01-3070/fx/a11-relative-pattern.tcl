namespace eval p::lib {proc format args {return U} ;# D ::p::lib::format
 namespace export format}
namespace eval p {namespace import lib::format
puts "S1=[catch {format %b 5} v]|$v|[catch {namespace origin format} o]|$o"}
puts "S2=[catch {format %b 5} v]|$v|[catch {namespace origin format} o]|$o"
