if {![llength [info commands coroutine]]} {
    puts legacy
    exit
}
proc indexComposite {} {lindex a[yield PAUSE] 0}
proc indexScript {} {lindex [set mark 1; yield PAUSE] 0}
proc listComposite {} {list a[yield PAUSE]}
proc listScript {} {list [set mark 1; yield PAUSE]}
foreach name {indexComposite indexScript listComposite listScript} {
    set before [catch {coroutine co $name} initial]
    if {$before} {
        puts [list $name first $before $initial]
        continue
    }
    puts [list $name $initial [co RESUME]]
}
