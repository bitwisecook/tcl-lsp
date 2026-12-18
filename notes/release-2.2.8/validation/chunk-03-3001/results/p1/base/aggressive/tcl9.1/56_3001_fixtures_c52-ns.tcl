puts "FXMARK 56_3001_fixtures_c52-ns"
namespace eval ns {
    variable n 0
    proc inc {} {variable n; incr n}
}
proc q {} {set n 1; ns::inc; return $n}
puts [q]
