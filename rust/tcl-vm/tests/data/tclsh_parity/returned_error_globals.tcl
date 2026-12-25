# A returned error reaches the global errorInfo and errorCode only once its level is spent.
proc report script {
    puts [list $script [catch {uplevel #0 $script} message] $message]
    puts [list $::errorInfo $::errorCode]
}
proc informed {} {return -code error -errorinfo {SOURCE INFO} -errorcode {SOURCE CODE} FAILURE}
proc uninformed {} {return -code error FAILURE}
proc coded {} {return -code error -errorcode {A B} FAILURE; set unreached 1}
proc outer {} {informed}
set errorInfo x
report informed
report {catch {return -code error -errorinfo ZZ -errorcode Q x}}
report {eval {return -code error -errorinfo ZY -errorcode Q x}}
report uninformed
report coded
report outer
report {eval informed}
