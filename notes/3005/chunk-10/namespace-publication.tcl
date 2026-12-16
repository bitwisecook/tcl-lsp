namespace eval ::here {interp alias {} rel::a {} list}
puts [list relative [namespace exists ::here::rel] [namespace exists ::rel]]
set code [catch {rename ::absent ::destination::command} result]
puts [list missing_rename $code $result [namespace exists ::destination]]
