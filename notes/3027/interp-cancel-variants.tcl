interp create child
interp create {child nested}
interp create sibling
interp create -- -dash
proc report {script} {
    set code [catch {uplevel 1 $script} result options]
    if {$code} {puts [list $code $result [dict get $options -errorcode]]} else {puts [list $code $result]}
}
report {interp cancel child}
report {interp eval child {list ready}}
report {interp eval child {list again}}
report {interp cancel -u {child nested} {stop now}}
report {interp eval sibling {list unaffected}}
report {child eval {nested eval {catch {list blocked}; list still-blocked}}}
report {interp eval {child nested} {list again}}
report {interp cancel -- -dash {}}
report {-dash eval {}}
report {-dash eval {list again}}
report {interp cancel missing}
report {interp cancel -}
report {interp cancel -- child message extra}
report {interp can -- child first}
report {interp cancel child second}
report {child eval {list skipped}}
report {child eval {catch {interp cancel}; list resumed}}
report {child eval {catch {interp cancel -unwind}; list unreachable}}
report {child eval {list cleared}}
