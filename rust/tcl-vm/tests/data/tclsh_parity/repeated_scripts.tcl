# A script that runs again sees the commands as they are now, also where a
# pass, or the script itself, replaces them.
proc say {} {return first}
proc other {} {return other}
set body {lappend out [say]; lappend out [say]}

set out {}
foreach pass {1 2 3} {
    if 1 $body
    if {$pass == 1} {proc say {} {return second}}
    if {$pass == 2} {rename say {}; rename other say}
}
puts $out

proc say {} {return whole}
set out {}
set body {
    lappend out [say]
    proc say {} [list return "part $pass"]
    lappend out [say]
}
foreach pass {1 2 3} {if 1 $body}
puts $out

set out {}
set body {lappend out [say]; rename say hidden; lappend out [catch {say} m] $m; rename hidden say}
foreach pass {1 2} {if 1 $body}
puts $out

set out {}
rename lappend tcl_lappend
proc lappend {name args} {upvar 1 $name v; tcl_lappend v "own:$args"}
set body {lappend out $pass}
foreach pass {1 2 3} {
    if 1 $body
    if {$pass == 2} {rename lappend {}; rename tcl_lappend lappend}
}
puts $out

# The split of a text that stops parsing is the same on each pass.
set out {}
set body "lappend out \[say\]; set x \"open"
foreach pass {1 2} {lappend out [catch {if 1 $body} m] $m}
puts $out

# The same text in another namespace runs that namespace's commands.
namespace eval a {proc say {} {return in-a}}
namespace eval b {proc say {} {return in-b}}
set body {say}
set out {}
foreach ns {a b a ::} {lappend out [namespace eval $ns $body]}
puts $out
