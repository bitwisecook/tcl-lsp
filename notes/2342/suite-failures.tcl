proc U args {incr ::fired}
proc P {} {
    array set a {}
    trace add variable a(missing) unset U
    set code [catch {unset a(missing)} message options]
    list $code $message [dict get $options -errorcode]
}
set fired 0
puts [list [P] $fired]
array set g {}
trace add variable g(missing) unset U
puts [list [catch {unset g(missing)} m] $m $errorCode]
set n g(missing2); trace add variable g(missing2) read U
puts [list [catch {set g(missing2)} m] $m $errorCode]
puts [list [catch {set $n} m] $m $errorCode]
set n arr(k)
puts [list [catch {array set $n {}} m] $m $errorCode]
proc Q {} {set n arr(k); array set $n {}}
puts [list [catch Q m] $m $errorCode]
proc Q2 {} {set n s; set s 1; array set $n {}}
puts [list [catch Q2 m] $m $errorCode]
