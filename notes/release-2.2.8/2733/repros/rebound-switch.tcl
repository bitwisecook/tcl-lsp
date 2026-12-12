rename switch originalSwitch
proc switch {args} {puts ignored}
switch -- a {a {puts [string le abc]}}
