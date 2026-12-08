set out {}
proc t {label script} {
    set code [catch {uplevel #0 $script} m]
    lappend ::out "$label: $code [list $m] [info exists ::n]"
}
t top {incr n}
unset -nocomplain n
t dynamic {set c incr; $c n 5}
unset -nocomplain n
proc p {} {incr x; return $x}
t local {p}
proc pa {} {array set a {k 1}; incr a(z); return $a(z)}
t local-elem {pa}
array set a {k 1}
t elem {incr a(z)}
t elem-array-missing {incr nosuch(z)}
proc u {} {upvar 1 fresh f; incr f}
t upvar {u}
set e 4
t existing {incr e}
proc tr args {error STOP}
set tv 1
trace add variable tv read tr
t read-trace {incr tv}
puts [join $out \n]
