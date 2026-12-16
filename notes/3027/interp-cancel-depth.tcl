proc report {script} {
    set code [catch {uplevel 1 $script} result options]
    if {$code} {puts [list $code $result [dict get $options -errorcode]]} else {puts [list $code $result]}
}
interp create child
interp create {child nested}
interp create {child sibling}
report {interp cancel child custom}
report {interp eval {child nested} {list ready}}
report {interp eval {child sibling} {list ready}}
report {interp eval child {list ready}}
report {interp cancel {child nested} custom}
report {interp eval child {list parent}}
report {interp eval {child nested} {list ready}}
report {interp cancel {child nested} custom}
report {interp eval {child nested} {list ready}}
report {interp eval {child nested} {list again}}
report {interp cancel {child nested} custom}
report {interp exists {child nested}}
report {interp eval {child nested} {list ready}}
report {interp cancel \{}
interp alias child parentCancel {} interp cancel child callback
report {child eval {catch {parentCancel} message; list caught $message}}
report {child eval {list recovered}}
interp alias child parentUnwind {} interp cancel -unwind child callback
report {child eval {catch {parentUnwind} message; list caught $message}}
report {child eval {list recovered}}
