array set values {first 1 second 2}
puts [list array [array exists values] [lsort [array names values]]]
set code [catch {array startsearch values} search]
if {$code} {
    puts [list start $code $search]
} else {
    puts [list start $code [regexp {^s-[0-9]+-values$} $search]]
    set elements {}
    while {[array anymore values $search]} {
        lappend elements [array nextelement values $search]
    }
    puts [list scanned [lsort $elements] [array anymore values $search]]
    puts [list finish [catch {array donesearch values $search} result] $result]
    puts [list retired [catch {array anymore values $search} result] $result]
}

proc report {script} {
    set code [catch {uplevel 1 $script} result]
    if {$code} {
        puts [list $code $result $::errorCode]
    } else {
        puts [list $code $result]
    }
}

# A search is a cursor, and an empty element name is a valid result.
array set ordered {e 1 a 2 {} 3 b 4}
set first [array startsearch ordered]
set second [array startsearch ordered]
puts [list handles $first $second]
puts [list peek [array anymore ordered $first] [array anymore ordered $first]]
set seen {}
while {[array anymore ordered $first]} {
    lappend seen [array nextelement ordered $first]
}
puts [list order $seen [array nextelement ordered $first]]
puts [list independent [array nextelement ordered $second]]
array donesearch ordered $second
puts [list reused [array startsearch ordered]]
set ordered(b) changed
report {array anymore ordered $second}
set ordered(new) added
report {array anymore ordered $first}
set search [array startsearch ordered]
unset ordered(e)
report {array nextelement ordered $search}
set search [array startsearch ordered]
unset ordered
array set ordered {replacement 1}
report {array donesearch ordered $search}

# The search belongs to the physical array; releases differ in handle spelling.
set search [array startsearch ordered]
proc aliasSearch {search} {
    upvar #0 ordered alias
    report {array anymore alias $search}
    report {array anymore alias s-1-alias}
}
aliasSearch $search
report {array anymore ordered s-01-ordered}
report {array anymore ordered invalid}
report {array anymore ordered s-1-values}
report {array startsearch missing}
report {array startsearch}
report {array nextelement ordered}

proc compiledArraySearch {} {
    array set local {key value}
    set search [array startsearch local]
    set key [array nextelement local $search]
    array donesearch local $search
    return $key
}
puts [list proc [compiledArraySearch]]
set member startsearch
set dynamic [array $member ordered]
puts [list dynamic [array nextelement ordered $dynamic]]
array donesearch ordered $dynamic
set private [info commands ::tcl::array::startsearch]
puts [list qualified $private]
if {[llength $private]} {
    set search [$private ordered]
    puts [list qualifiedKey [::tcl::array::nextelement ordered $search]]
    ::tcl::array::donesearch ordered $search
}

# Array operation traces run even when the search does not read a value.
set traced {}
proc logArraySearch {name1 name2 op} {
    lappend ::traced [list $name1 $name2 $op]
}
trace add variable ordered array logArraySearch
set search [array startsearch ordered]
array anymore ordered $search
array nextelement ordered $search
array donesearch ordered $search
array statistics ordered
trace remove variable ordered array logArraySearch
puts [list traces $traced]

# Tcl hash tables retain their grown bucket array after elements are removed.
puts [array statistics values]
array set grown {}
puts [lindex [split [array statistics grown] "\n"] end]
for {set i 0} {$i < 12} {incr i} {
    set grown($i) $i
}
array unset grown *
set grown(a) 1
puts [array statistics grown]

# The hash sees Tcl's stored encoding of NUL, and the cursor returns the key.
set nul "a\u0000"
set grown($nul) 2
puts [lrange [split [array statistics grown] "\n"] 0 3]
set search [array startsearch grown]
set lengths {}
while {[array anymore grown $search]} {
    lappend lengths [string length [array nextelement grown $search]]
}
puts [lsort -integer $lengths]
array donesearch grown $search

# Tracing an absent element inserts a physical entry and invalidates searches.
array set tracedArray {live 1}
set search [array startsearch tracedArray]
trace add variable tracedArray(shell) read logArraySearch
report {array anymore tracedArray $search}
puts [list defined [array size tracedArray]]
puts [lindex [split [array statistics tracedArray] "\n"] 0]
set search [array startsearch tracedArray]
puts [list visited [array nextelement tracedArray $search] [array anymore tracedArray $search]]
trace remove variable tracedArray(shell) read logArraySearch
puts [list afterRemoval [array anymore tracedArray $search]]
puts [lindex [split [array statistics tracedArray] "\n"] 0]
array donesearch tracedArray $search

# A trace installed during a read keeps the refilled undefined element alive.
proc retraceElement {base key op} {
    unset ::retraceArray($key)
    trace add variable ::retraceArray($key) read logArraySearch
}
array set retraceArray {x X y Y}
trace add variable retraceArray(x) read retraceElement
puts [list retraced [array get retraceArray] [array size retraceArray]]
puts [lindex [split [array statistics retraceArray] "\n"] 0]
puts [trace info variable retraceArray(x)]

# An element alias retains an undefined hash entry until the last alias dies.
proc holdArrayElement {search} {
    upvar 1 linkedArray linkedArray
    upvar 1 linkedArray(shell) element
    report {array anymore linkedArray $search}
    puts [list alias [array size linkedArray] [lindex [split [array statistics linkedArray] "\n"] 0]]
    upvar 1 linkedArray(shell) another
    upvar 1 otherElement element
    puts [list oneAlias [lindex [split [array statistics linkedArray] "\n"] 0]]
}
proc searchWithElementAlias {} {
    array set linkedArray {live 1}
    holdArrayElement [array startsearch linkedArray]
    puts [list afterAlias [lindex [split [array statistics linkedArray] "\n"] 0]]
}
searchWithElementAlias

array set linkedArray {live 1}
holdArrayElement [array startsearch linkedArray]
puts [list afterGlobalAlias [lindex [split [array statistics linkedArray] "\n"] 0]]

# A new alias for the collected key invalidates a second search as well.
holdArrayElement [array startsearch linkedArray]

# A trace registered through an alias retains the shell after the alias dies.
proc traceElementAlias {} {
    upvar #0 tracedAlias(shell) element
    trace add variable element read logArraySearch
}
traceElementAlias
puts [list afterTracedAlias [array size tracedAlias] [lindex [split [array statistics tracedAlias] "\n"] 0]]
trace remove variable tracedAlias(shell) read logArraySearch
puts [list afterAliasTrace [lindex [split [array statistics tracedAlias] "\n"] 0]]

# Tcl 9 recovers the parent array when unsetting through an element alias.
array set unsetArray {x 1}
upvar #0 unsetArray(x) unsetAlias
set search [array startsearch unsetArray]
unset unsetAlias
report {array anymore unsetArray $search}
puts [list unsetAliasEntry [lindex [split [array statistics unsetArray] "\n"] 0]]
set unsetAlias 2
set search [array startsearch unsetArray]
unset unsetArray(x)
report {array anymore unsetArray $search}

proc compiledUnsetAlias {} {
    array set localArray {live value}
    upvar 0 localArray(live) ref
    set search [array startsearch localArray]
    unset ref
    report {array anymore localArray $search}
}
compiledUnsetAlias
