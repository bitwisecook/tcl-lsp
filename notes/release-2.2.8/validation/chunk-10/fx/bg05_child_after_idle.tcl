# error raised in an after idle inside a child, delivered by parent update
interp create c
proc ph {msg opts} { lappend ::log [list parent $msg] }
set log {}
interp alias c report {} lappend ::log
c eval {
  proc ch {msg opts} { report [list child $msg [dict get $opts -code]] }
  interp bgerror {} ch
  after idle {error child-idle}
}
interp bgerror {} ph
after idle {error parent-idle}
update
puts [list log $log]
set log {}
c eval {interp bgerror {} ::tcl::Bgerror; proc bgerror m {report [list legacy $m $::errorInfo]}}
c eval {after idle {error child-legacy}}
update idletasks
puts [list log2 $log]
