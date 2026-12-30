proc t args {
  set ::errorCode {}
  set c [catch {uplevel #0 $args} m]
  puts [list $args $c $m [expr {$c ? $::errorCode : {}}]]
}
t trace add command nosuch delete foo
t trace add execution nosuch enter foo
t trace remove command nosuch delete foo
t trace info command nosuch
t trace info execution nosuch
t namespace origin nosuch
t rename nosuch x
t nosuch
t info args nosuch
t interp hide {} nosuch
t interp invokehidden {} nosuch
t interp create a::b
t interp create -bogus
