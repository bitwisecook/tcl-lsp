# #3076: A failed array element lookup must end active array searches (both runtimes)
array set a {x 1}
set s [array startsearch a]
catch {set a(nope)}
puts [catch {array nextelement a $s} r]; puts $r
