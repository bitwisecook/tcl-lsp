# #3003: empty split results and repeat counts.
puts [list [split {}] [llength [split {}]] [llength [split {} ,]]]
puts [catch {llength [lrepeat 010 a]} r]:$r
puts [catch {string length [string repeat a 010]} r]:$r
puts [catch {lrepeat 0 a} r]:$r
puts [catch {lrepeat -1 a} r]:$r
puts [catch {lrepeat 2} r]:$r
puts [catch {llength [lrepeat 0x3 a b]} r]:$r
puts [catch {llength [lrepeat " 2" a b]} r]:$r
