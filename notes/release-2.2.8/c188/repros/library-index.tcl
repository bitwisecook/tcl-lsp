set commands {auto_execok auto_import auto_load auto_load_index auto_mkindex auto_mkindex_old auto_qualify auto_reset bgerror foreachLine parray ::pkg::create pkg_mkIndex readFile tcl_findLibrary tclLog tclPkgSetup tclPkgUnknown unknown writeFile}
foreach command $commands {
    set initial($command) [expr {[namespace which -command $command] ne {}}]
}
auto_load_index
foreach command $commands {
    if {[string match ::* $command]} {
        set indexName $command
    } else {
        set indexName [string trimleft $command :]
    }
    if {$initial($command)} {
        set status initial
    } elseif {[info exists auto_index($indexName)]} {
        set status autoload
    } else {
        set status absent
    }
    puts [list $command $status]
}
