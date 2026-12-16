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
report {array nextelement ordered}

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
