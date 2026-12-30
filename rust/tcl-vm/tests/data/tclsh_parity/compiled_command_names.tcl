# The name in an argument-count error of a renamed command: Tcl 8.4 prints the
# original one where it compiled the call.
foreach script {
    zz ::zz {eval {zz}} {eval [list zz]} {$cmd} {eval $cmd} {z\x7a} {{zz}} {"zz"}
    {uplevel 0 {zz}} {if 1 {zz}} {namespace eval n {zz}} al
} {
    set cmd zz
    rename while zz
    interp alias {} al {} zz
    set code [catch $script message]
    rename zz while
    puts [list $script $code $message]
}
foreach command {
    append break catch continue expr for foreach incr lappend llength set while
    lindex string
} {
    foreach script {zz {zz a b c d e f g} {proc q {} zz; q} {proc q {} {if 1 {zz}}; q}} {
        interp create child
        child eval [list rename $command zz]
        set code [catch {child eval $script} message]
        if {[string match "wrong # args*" $message]} {
            puts [list $command $script $message]
        }
        interp delete child
    }
}
