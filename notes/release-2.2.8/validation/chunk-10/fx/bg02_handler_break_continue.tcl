# break from handler drops remaining queued reports; continue does not
set log {}
proc hb {msg opts} { lappend ::log [list hb $msg]; return -code break }
proc hc {msg opts} { lappend ::log [list hc $msg]; return -code continue }
catch {interp bgerror {} hb}
after 0 {error a1}
after 0 {error a2}
after 0 {lappend ::log tick}
update
puts [list break $log]
set log {}
catch {interp bgerror {} hc}
after 0 {error b1}
after 0 {error b2}
update
puts [list continue $log]
