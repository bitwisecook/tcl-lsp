namespace eval ns {
 namespace export x*
 proc x1 {} {}
 proc x2 {} {}
 namespace ensemble create -map {a x1 b x2}
}
puts [catch {ns c} msg]:$msg
