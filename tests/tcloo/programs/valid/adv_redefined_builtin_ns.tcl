oo::class create C {constructor {} {proc [namespace current]::string {args} {return hijack}}; method m {} {return [string length abc]}}
puts [[C new] m]
