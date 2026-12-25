# #2743: Tcl 9's `format %a`.
proc t s {set c [catch {uplevel #0 $s} m]; puts "$s -> $c <$m>"}
if {[info tclversion] < 9} {t {format %a 1.5}; t {format %A 1.5}; exit}
foreach f {%a %.0a %.2a %#.0a %20a %-20aq %020a %+a {% a} %.20a %013.3a %1$a} {
  foreach v {1.5 -1.5 0 -0.0 1.0 3 0.1 1.99999 1e-310 5e-324 1.7976931348623157e308 Inf -Inf} {t [list format $f $v]}
}
t {format %a x}
t {format %a}
t {format %la 1}
t {format %ha 1}
t {format %lla 1.5}
proc p {} {format %a 2.5}
t p
