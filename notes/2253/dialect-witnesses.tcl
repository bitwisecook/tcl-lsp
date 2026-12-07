set vars "message {options"
puts [list list [catch {llength $vars} message] $message]
puts [list foreach [catch {foreach $vars {1} {set touched yes}} message] $message]
set lambda "{} {rename set saved_set"
puts [list apply [catch {apply $lambda} message] $message]
