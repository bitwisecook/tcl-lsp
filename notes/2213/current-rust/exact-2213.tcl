set rc [catch {package vcompare 1+x 1} result]
if {$rc} {set detail $errorCode} else {set detail {}}
puts [list $rc $result $detail]
