# usage: h.tcl irule ; events share one global scope like a connection
foreach n {HTTP IP LB} {namespace eval $n {}}
set __o {}; set __u 0
proc when {ev args} {set ::__b($ev) [lindex $args end]}
proc __l {args} {lappend ::__o [join $args]}
foreach c {pool node reject drop HTTP::respond HTTP::redirect snat persist HTTP::close} {proc $c {args} "__l $c \$args"}
proc log {args} {__l log [lindex $args end]}
proc HTTP::header {s args} {__l hdr $s $args; return "h[lindex $args 0]"}
proc HTTP::uri {args} {return /u$::__u}
proc HTTP::status {} {return 200}
proc IP::client_addr {} {return 10.0.0.1}
proc LB::server {args} {return 1.1.1.1}
rename after __after
proc after {ms args} {lappend ::__q [join $args]}
set __q {}
proc call {args} {uplevel 1 $args}
source [lindex $argv 0]
proc __fire {ev} {
  if {![info exists ::__b($ev)]} return
  __l "-$ev"
  if {[catch {uplevel #0 $::__b($ev)} m]==1} {__l ERR $m}
  set q $::__q; set ::__q {}
  foreach s $q {if {[catch {uplevel #0 $s} m]==1} {__l AERR $m}}
}
__fire CLIENT_ACCEPTED
for {set __u 0} {$__u<3} {incr __u} {foreach e {HTTP_REQUEST HTTP_REQUEST_DATA LB_SELECTED SERVER_CONNECTED HTTP_REQUEST_SEND HTTP_RESPONSE HTTP_RESPONSE_DATA} {__fire $e}}
__fire CLIENT_CLOSED
puts [join $__o \n]
