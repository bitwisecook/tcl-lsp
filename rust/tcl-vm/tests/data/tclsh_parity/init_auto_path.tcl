# The command 9.1's init.tcl calls to set auto_path; no other release has it.
puts [llength [info commands ::tcl::InitAutoPath]]
if {[llength [info commands ::tcl::InitAutoPath]]} {
    set tcl_library /opt/t/library
    set tcl_pkgPath {/p /opt/t}
    set env(TCLLIBPATH) "/x /x"
    # The directory beside the executable's own differs from one host to another.
    proc show {} {
        foreach directory $::auto_path {
            if {[lsearch -exact {/x /opt/t/library /opt/t /p /one} $directory] >= 0} {puts $directory}
        }
    }
    unset -nocomplain auto_path
    puts [string equal [::tcl::InitAutoPath] $auto_path]
    show
    set auto_path {/one /one}
    ::tcl::InitAutoPath
    show
    set bad [string index "\{" 0]
    foreach script {
        {::tcl::InitAutoPath a}
        {tcl::InitAutoPath a}
        {set auto_path $bad; ::tcl::InitAutoPath}
        {unset auto_path; set env(TCLLIBPATH) $bad; ::tcl::InitAutoPath}
        {info exists auto_path}
    } {
        puts [list [catch $script message] $message $errorCode]
    }
    interp create -safe s
    puts [s eval {
        list [info exists auto_path] [::tcl::InitAutoPath] $auto_path \
            [set auto_path /q] [::tcl::InitAutoPath] $auto_path
    }]
}
