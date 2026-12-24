proc t args {
  set ::errorCode {}
  set c [catch {uplevel #0 $args} m]
  puts [list $args $c $m [expr {$c ? $::errorCode : {}}]]
}
interp create a; interp create {a b}; interp create {a b c}; interp create -safe s; interp create {a {x y}}
foreach p {{} a {a b} {a nope} nope {nope b} \{ {a {x y}} { a } {a {}} {{}}} {
  foreach s {issafe exists slaves children hidden aliases marktrusted recursionlimit bgerror debug {eval}} {
    if {$s eq "eval"} {t interp eval $p set tcl_interactive} else {t interp $s $p}
  }
  t interp alias $p foo
  t interp alias $p foo {}
  t interp alias $p foo $p bar
  t interp target $p foo
  t interp limit $p command
  t interp hide $p pwd
  t interp invokehidden $p pwd a
  t interp expose $p pwd
  t interp create $p
  t interp share {} stdout $p
}
t interp delete {a {x y}}
t interp slaves a
t interp create {a b}
t interp create "a {b"
t interp create {q r}
t interp create {a {p q}}
t interp create
t interp create -bogus
t interp create -safe -- -foo
t interp create a b
t interp delete a s
t interp exists {a b}
t interp slaves
t a slaves
foreach s {x {} e c al h i m r d l b de t sh ta tr set} {t interp $s; t -foo $s}
t -foo delete
t interp
t -foo
