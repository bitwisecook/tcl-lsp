puts [info patchlevel]
set code [catch {interp cancel} message]
puts [list $code $message $::errorCode]
