# cancel scheduled from parent timer while child waits in update; bounded
interp create c
interp alias c tick {} apply {{} { interp cancel c from-timer }}
set guard [after 3000 {set ::done timeout}]
after 10 {set ::done ok}
puts [list r [catch {c eval {
  after 0 tick
  set n 0
  while {$n < 100000} { incr n; if {$n % 1000 == 0} update }
  list finished $n
}} res] $res]
vwait ::done
after cancel $guard
puts [list done $::done after [catch {c eval {list ok}} res] $res]
