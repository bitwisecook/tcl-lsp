if {[package vcompare [info tclversion] 8.6] < 0} {
    puts legacy
} else {
    proc from_parent {how} {
        if {$how eq "unwind"} {
            interp cancel -unwind child canceled
        } else {
            interp cancel child canceled
        }
        error original
    }
    foreach {kind script} {
        proc-literal {proc test {} {global result options; catch {alias unwind} result options}; test}
        proc-script-var {proc test {} {global result options; set script {alias unwind}; catch $script result options}; test}
        proc-command-var {proc test {} {global result options; set name catch; $name {alias unwind} result options}; test}
        proc-name-var {proc test {} {global result options; set name result; catch {alias unwind} $name options}; test}
        proc-traced {proc observe args {}; trace add execution catch enter observe; proc test {} {global result options; catch {alias unwind} result options}; test}
        direct {catch {alias unwind} result options}
        proc-self {proc test {} {global result options; catch {interp cancel -unwind} result options}; test}
        proc-ordinary {proc test {} {global result options; catch {alias ordinary} result options}; test}
        proc-ordinary-word {proc test {} {global result options; set script {alias ordinary}; catch $script result options}; test}
        proc-ordinary-invoke {proc test {} {global result options; set name catch; $name {alias ordinary} result options}; test}
        proc-ordinary-nested {proc test {} {global result options; proc nested {} {alias ordinary}; catch {nested} result options}; test}
        proc-try {proc test {} {global result options cleanup; try {alias unwind} on error {result options} {} finally {set cleanup ran}}; test}
    } {
        interp create child
        interp alias child alias {} from_parent
        set code [catch {child eval $script} result options]
        set state [child eval {list [info exists result] [info exists options] [info exists cleanup]}]
        puts [list $kind $code $result [expr {$code ? [dict get $options -errorcode] : {}}] $state]
        interp delete child
    }
}
