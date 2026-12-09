proc walk {cmd depth} {
    if {![namespace ensemble exists $cmd]} return
    set map [namespace ensemble configure $cmd -map]
    foreach {sub target} $map {
        set t [lindex $target 0]
        if {[info commands $t] ne "" && [namespace ensemble exists $t]} {
            puts "[string repeat {  } $depth]$cmd $sub -> $target (ensemble, map: [dict keys [namespace ensemble configure $t -map]])"
            walk $t [expr {$depth+1}]
        }
    }
}
puts [info patchlevel]
foreach e {array binary chan clock dict encoding file info namespace string zlib unicode} {
    if {[info commands ::$e] ne ""} {walk ::$e 1}
}
