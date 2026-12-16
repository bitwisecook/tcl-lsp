# child's handler (an alias) deletes the child; second queued error must not run
interp create c
set log {}
proc kill {msg opts} { lappend ::log [list kill $msg]; interp delete c }
interp alias c kill {} kill
c eval {
  interp bgerror {} kill
  after 0 {error one}
  after 0 {error two}
  after 0 {kill-should-not-run}
}
update
puts [list log $log exists [interp exists c]]
after 0 {lappend ::log parent-after}
update
puts [list log $log]
