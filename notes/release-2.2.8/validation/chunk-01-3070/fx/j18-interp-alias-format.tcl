interp alias {} ::myfmt {} ::format
puts "T1=[catch {myfmt} v]|$v|[catch {namespace origin myfmt} o]|$o"
namespace eval n {namespace import ::myfmt}
puts "S2=[catch {format %b 5} v]|$v|[catch {namespace origin format} o]|$o"
