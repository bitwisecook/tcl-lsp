# Opening a file precedes decoding even if the encoding is unknown.
proc report {label script} {
    set status [catch {uplevel #0 $script} result]
    puts [list $label $status $result $::errorCode]
}
set missing tcl-lsp-missing-source-file/index.tcl
report source-missing [list source $missing]
if {[package vcompare [info tclversion] 8.5] >= 0} {
    report source-missing-with-encoding [list source -encoding bad-source-encoding $missing]
}

# The default handler's argv starts with its fully qualified name, including
# when dispatch falls back from a namespace with a shadowing command.
proc ::unknown args {return [info level 0]}
namespace eval ::callers {
    proc unknown args {return shadowed}
    proc invoke {} {missing-command inside}
    puts [list namespace [invoke]]
}
puts [list global [missing-command outside]]
if {[package vcompare [info tclversion] 8.5] >= 0} {
    namespace eval ::callers {
        proc handler args {return [info level 0]}
        namespace unknown handler
        puts [list custom [invoke]]
    }
    rename ::unknown {}
    namespace eval ::callers {
        rename unknown {}
        puts [list custom-bare [unknown]]
        puts [list custom-absolute [::unknown]]
        namespace unknown unavailable-handler
        report missing-handler {namespace eval ::callers {missing-command}}
    }
}
