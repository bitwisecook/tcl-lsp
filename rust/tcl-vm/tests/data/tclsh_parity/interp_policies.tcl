proc t args {
  set ::errorCode {}
  set c [catch {uplevel #0 $args} m]
  puts [list $args $c $m [expr {$c ? $::errorCode : {}}]]
}
interp create -safe s; interp create n; interp create {n k}
s eval {
  proc t args {
    set ::errorCode {}
    set c [catch {uplevel #0 $args} m]
    lappend ::log [list $args $c $m [expr {$c ? $::errorCode : {}}]]
  }
  foreach p {{} kid nope} {
    if {$p eq "kid"} {interp create kid}
    t interp hide $p set
    t interp hide $p nosuch
    t interp hide $p set a::b
    t interp expose $p open
    t interp expose $p open a::b
    t interp invokehidden $p open x
    t interp invokehidden $p -bogus open x
    t interp invokehidden $p -global
    t interp marktrusted $p
    t interp recursionlimit $p 50
    t interp recursionlimit $p
    t interp limit $p commands
    t interp limit $p commands -value 9
    t interp limit $p time -seconds 9
    t interp issafe $p
    t interp debug $p
    t interp bgerror $p foo
    t interp delete $p
  }
  interp create kid
  foreach a {{hide set} {expose set} {expose open} {invokehidden open x} {invokehidden -bogus x} marktrusted {recursionlimit 50} recursionlimit {limit commands} {limit commands -value 9} {limit bogus} issafe {hidden x} {aliases x} {issafe x} debug {debug -frame} {debug -frame 1} {debug a b c} hide expose invokehidden limit eval alias {alias a b c} {bgerror foo}} {
    eval [list t kid] $a
  }
}
foreach r [s eval {set log}] {puts $r}
# hiding rules
foreach a {{hide {} nosuch} {hide {} set a::b} {hide {} ::set} {hide {} n::x} {expose {} nosuch} {expose {} nosuch a::b} {hide {} gets} {hide {} read gets} {expose {} gets read} {expose {} gets} {recursionlimit {} 0} {recursionlimit {} -1} {limit {} bogus} {limit n bogus} {limit n commands} {limit n commands -bogus} {limit n commands -value -1} {limit n commands -granularity 0} {limit n commands -command} {limit n time -milliseconds 5} {limit n time -seconds -3} {limit n time} {limit n commands -value 1 -granularity} {debug n} {debug n -frame} {debug n -fr maybe} {debug n -x} {debug n -frame 1} {debug n -frame 0} {invokehidden n nosuch} {invokehidden n -namespace x} {invokehidden n -namespace} {delete {}} {delete nope} {delete n nope} {create n} {exists a b} {issafe a b} {hidden a b} {aliases a b} {children a b} {slaves a b} {marktrusted} {marktrusted n x} {eval} {eval n}} {
  eval [list t interp] $a
}
# target
catch {interp create n}; interp create {n k}; interp create z
interp alias n up {} set; interp alias n self n set; interp alias n down {n k} set; interp alias n side z set; interp alias {n k} up n set; interp alias {n k} top {} set
interp alias {} dn n set; interp alias {} own {} set
foreach a {{n up} {n self} {n down} {n side} {{n k} up} {{n k} top} {{} dn} {{} own} {n nope}} {eval [list t interp target] $a}
n eval {proc t args {catch {uplevel #0 $args} m; set ::errorCode; list $args $m $::errorCode}; set errorCode {}}
puts [n eval {t interp target {} up}]; puts [n eval {t interp target {} side}]; puts [n eval {t interp target {} self}]; puts [n eval {t interp target {} down}]; puts [n eval {t interp target k top}]; puts [n eval {t interp target k up}]
t n eval {side q 5}; t z eval {set q}; t n eval {down q 6}; t interp eval {n k} {set q}; t dn q 7; t n eval {set q}
interp delete z; t n eval {side q 5}; t interp aliases n; t interp target n side
rename n m; t interp target n up; t m up; t m set x 1; t m delete
