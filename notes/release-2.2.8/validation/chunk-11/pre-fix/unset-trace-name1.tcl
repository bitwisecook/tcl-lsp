proc tr {args} { lappend ::log $args }
foreach how {direct eval uplevel proc} {
    array set d {x 1}
    trace add variable d unset tr
    set log {}
    switch $how {
        direct {unset d(x)}
        eval {eval {unset d(x)}}
        uplevel {proc u {} {uplevel 1 {unset d(x)}}; u}
        proc {proc q {} {global d; unset d(x)}; q}
    }
    puts "$how=$log"
    trace remove variable d unset tr
    unset -nocomplain d
}
