proc format args {return G} ;# D ::format
puts "S1=[catch {format %b 5} v]|$v|[catch {namespace origin format} o]|$o"
namespace eval n {puts "S2=[catch {format %b 5} v]|$v|[catch {namespace origin format} o]|$o"}
rename ::format {}
puts "S3=[catch {format %b 5} v]|$v|[catch {namespace origin format} o]|$o"
namespace eval n {puts "S4=[catch {format %b 5} v]|$v|[catch {namespace origin format} o]|$o"}
