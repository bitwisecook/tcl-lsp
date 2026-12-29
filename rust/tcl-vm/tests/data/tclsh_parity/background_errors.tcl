# #3074: a callback's failure reaches its own interpreter's handler, and a
# handler's failure, break or deletion is reported as tclsh does.
interp create c
catch {puts [c bgerror]} r; puts $r
c eval {proc bgerror m {puts [list child $m]; puts $::errorInfo}}
c eval {after 0 {error x}}
update
proc bgerror m {puts [list legacy $m]; puts $::errorInfo; puts $::errorCode}
after 0 {return -code error x}
after 0 {break}
after 0 {continue}
after 0 {return ok}
after 0 {return -code 7 seven}
after 0 {proc f {} {return -code break}; f}
after 0 {error plain}
update
after 0 {
  set a 1
  error multi
}
update
puts done
