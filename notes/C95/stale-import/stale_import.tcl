namespace eval ::source_ns {namespace export original; proc original {} {return ok}}
namespace eval ::import_ns {namespace import ::source_ns::original}
set initial_code [catch {::import_ns::original} initial_message]
puts [list initial $initial_code $initial_message]
rename ::source_ns::original {}
set code [catch {::import_ns::original} message]
puts [list stale $code $message $::errorCode]
