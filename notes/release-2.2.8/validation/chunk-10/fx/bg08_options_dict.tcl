# returned options passed to handler: -code -level -errorcode -errorinfo, return -code error
set log {}
proc h {msg opts} {
  lappend ::log [list $msg [dict get $opts -code] [dict get $opts -level] [dict get $opts -errorcode] [lindex [split [dict get $opts -errorinfo] \n] 0]]
}
interp bgerror {} h
after 0 {error plain}
after 0 {error withcode {} {MY CODE 1}}
after 0 {return -code error -errorcode {RET X} ret-err}
proc p {} {error inproc}
after 0 p
update
foreach l $log { puts $l }
