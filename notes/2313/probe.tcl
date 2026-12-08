proc t {label script} {
    set code [catch {uplevel #0 $script} m]
    set ec [expr {[info exists ::errorCode] ? $::errorCode : "-"}]
    puts "$label: $code [list $m] [list $ec] [info exists ::n]"
    unset -nocomplain ::errorCode
}
t top {incr n}
unset -nocomplain n
t top-amount {incr n 5}
unset -nocomplain n
t dynamic {eval [list incr n]}
unset -nocomplain n
t dynamic-cmd {set c incr; $c n}
unset -nocomplain n
proc p {} {incr x; return $x}
t local {p}
proc pa {} {array set a {k 1}; incr a(z); return $a(z)}
t local-elem {pa}
array set a {k 1}
t elem-missing {incr a(z)}
t elem-array-missing {incr nosuch(z)}
set e 4
t existing {incr e}
proc u {} {upvar 1 fresh f; incr f}
t upvar-missing {u}
proc tr args {error STOP}
set tv 1
trace add variable tv read tr
t read-trace {incr tv}
