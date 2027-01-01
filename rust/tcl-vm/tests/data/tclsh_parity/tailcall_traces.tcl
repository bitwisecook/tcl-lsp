# The commands `errorInfo` names after a `tailcall` or `yieldto` replacement fails.
proc f {} {tailcall error x}
catch f; puts $errorInfo
proc g {} {tailcall h 1 2}
proc h args {
 error y}
catch g; puts $errorInfo
proc k {} {tailcall nosuch 1}
catch k; puts $errorInfo
proc t {} {tailcall f}
catch t; puts $errorInfo
coroutine c apply {{} {yieldto error z}}
puts $errorInfo
