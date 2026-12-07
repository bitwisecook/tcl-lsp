set rc [catch {package ifneeded foo 1.2a1 {package provide foo 1.2a1}} msg]
puts [list $rc $msg [package versions foo]]
