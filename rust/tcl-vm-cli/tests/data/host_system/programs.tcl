# The system as a script sees it, and the programs it finds.
proc show {script} {
    set code [catch {uplevel #0 $script} result]
    puts "$script => $code [list $result]"
}
foreach name {
    byteOrder engine machine os pathSeparator platform pointerSize wordSize user
} {
    show "set tcl_platform($name)"
}
show {info sharedlibextension}
show {encoding system}
show {info exists env(PATH)}
show {set env(HOST_SYSTEM_test) 1; info exists env(host_system_TEST)}
show {unset env(HOST_SYSTEM_test); info exists env(HOST_SYSTEM_test)}
show {file nativename ~}

if {$tcl_platform(platform) eq "windows"} {
    show {lsearch -all -inline [lsort [array names env]] {[PpCc][AaOo][TtMm][HhSs]*}}
    show {set env(comspec)}
    show {set env(HOME)}
    foreach name {
        cmd CMD cmd.exe dir copy type set nosuch notepad notepad.exe regedit reg where
        {C:/Windows/System32/cmd.exe} {C:\Windows\System32\cmd} find sort
    } {
        show [list auto_execok $name]
    }
    show {exec cmd /c echo hello}
    show {exec {*}[auto_execok echo] hello}
    show {exec cmd.exe /c {echo a& echo b}}
    show {exec cmd /c exit 3}
    show {exec cmd /c "echo wrong 1>&2"}
    show {exec nosuch}
    show {exec no/such}
    show {set env(HOST_SYSTEM) passed; exec cmd /c echo %HOST_SYSTEM%}
    close [open script.bat w]
    show {
        set channel [open script.bat w]
        puts $channel "@echo off\necho from %1"
        close $channel
        exec script.bat x
    }
    show {exec ./script x}
    show {exec script x}
    show {auto_execok ./script}
    show {auto_execok script}
} else {
    foreach name {sh ls nosuch /bin/sh ./script} {show [list auto_execok $name]}
    show {exec sh -c {echo hello}}
    show {exec sh -c {exit 3}}
    show {exec sh -c {echo wrong 1>&2}}
    show {exec nosuch}
    show {
        set channel [open script w]
        puts $channel "#!/bin/sh\necho from \$1"
        close $channel
        file attributes script -permissions 0755
        exec ./script x
    }
}
