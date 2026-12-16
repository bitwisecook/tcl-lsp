# handler entering a nested vwait; errors during the nested wait
set log {}
set guard [after 2000 {set ::done timeout; set ::inner timeout}]
proc h {msg opts} {
  lappend ::log [list enter $msg]
  if {$msg eq "outer"} {
    after 10 {error inner-err}
    after 20 {set ::inner ok}
    vwait ::inner
  }
  lappend ::log [list leave $msg]
}
interp bgerror {} h
after 0 {error outer}
after 50 {set ::done ok}
vwait ::done
after cancel $guard
puts [list done $done inner $inner]
puts [list log $log]
