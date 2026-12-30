# A script that a command runs changes the list the command walks, reads it as
# a dictionary, or replaces the value just stored.

proc attempt {body} {
    set code [catch {uplevel 1 $body} result]
    return "$code $result"
}
set changes {
    {lappend L q}
    {set L {}}
    {unset L}
    {llength $L}
    {catch {dict set L a z}}
    {catch {dict size $L}}
    {set L [list $L $L]}
}
proc compare {a b} {
    upvar #0 L L change change
    catch $change
    string compare $a $b
}
proc changed {args} {
    upvar #0 L L change change
    if {[incr ::depth] > 2} return
    catch $change
}
proc fresh {} {
    global L
    catch {unset L}
    set ::depth 0
    set L [list a [string repeat 1 3] b [string repeat 2 3]]
}

foreach change $changes {
    puts "== $change"
    set out {}
    fresh
    foreach {k v} $L x $L {catch $change; append out $k $v $x}
    puts "foreach $out"
    fresh
    puts "lsort [attempt {lsort -command compare $L}]"
    fresh
    puts "lsort -index [attempt {
        lsort -index 0 -command compare [list [list b 1] [list a 2]]
    }]"
    fresh
    puts "lsort -unique [attempt {lsort -unique -command compare $L}]"
    fresh
    trace add variable L write changed
    puts "lassign [attempt {foreach {x L y} $L break; set y}]"
    foreach command {
        {append L x}
        {lappend L x}
        {lset L 1 [string repeat x 3]}
        {incr L}
        {scan {5 6} {%d %d} L L}
        {regexp (.) abc L}
        {regsub a abc b L}
        {binary scan abc a2 L}
    } {
        # 8.4 fails `append` without a message where the trace unsets.
        if {$change eq "unset L" && [info tclversion] < 8.5} continue
        fresh
        trace add variable L write changed
        puts "$command: [attempt $command] [info exists L]"
    }
    catch {unset A}
    fresh
    trace add variable A write changed
    puts "array set [attempt {array set A $L}] [array size A]"
    unset A
}

fresh
trace add variable L read changed
set change {unset L}
puts "read [attempt {expr {$L eq "a"}}]"
puts "read [info exists L]"
if {[info tclversion] < 8.5} exit

foreach change $changes {
    puts "== $change"
    foreach command {
        {lassign $L x L y}
        {lassign $L L}
        {lassign {} L}
        {ledit L 0 0 x}
        {lpop L}
        {regsub -all -command {[ab]} $L compare}
        {lmap k $L {catch $change; set k}}
    } {
        if {[info commands [lindex $command 0]] eq ""} continue
        if {[info tclversion] < 9 && [lindex $command 0] eq "regsub"} continue
        fresh
        trace add variable L write changed
        puts "$command: [attempt $command] [info exists L]"
    }
}
puts [catch {switch a "a {b} c {d}x"} message]$message
