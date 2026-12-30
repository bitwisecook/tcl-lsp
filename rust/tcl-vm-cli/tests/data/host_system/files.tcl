# Files and directories: long names, identity, links, times and refusals.
proc show {script} {
    set code [catch {uplevel #0 $script} result options]
    set reason [expr {$code == 1 ? [dict get $options -errorcode] : {}}]
    puts "$script => $code [list $result] $reason"
}
proc touch {name {text {}}} {
    set channel [open $name w]
    puts -nonewline $channel $text
    close $channel
}

set long .
for {set i 0} {$i < 30} {incr i} {append long /directory_$i}
show {file mkdir $long; file isdirectory $long}
show {touch $long/file.txt text; file size $long/file.txt}
show {expr {[string length [file normalize $long]] - [string length [pwd]]}}
show {glob -directory $long -tails *}
show {set channel [open $long/file.txt]; set text [read $channel]; close $channel; set text}
show {file rename $long/file.txt $long/other.txt; file exists $long/other.txt}
show {file copy $long $long/../copied; file exists $long/../copied/other.txt}
show {set old [pwd]; cd $long; set tail [file tail [pwd]]; cd $old; set tail}
show {file delete -force directory_0; file exists directory_0}

file mkdir Sub
touch f.txt 0123456789
touch Sub/inner x
show {file stat f.txt entry; lsort [array names entry]}
show {list $entry(size) $entry(type) $entry(nlink) [expr {$entry(ino) != 0}] [format %o $entry(mode)]}
show {file stat Sub entry; list $entry(type) [format %o $entry(mode)]}
show {file link -hard hard f.txt; file stat hard entry; set entry(nlink)}
show {file type hard}
show {file link -hard hard2 Sub}
show {file link hard f.txt}
show {file link new nope}
show {file link f.txt}
show {file readlink f.txt}
show {file readlink Sub}
show {file readlink nope}
show {file mtime f.txt 1000000000; file mtime f.txt}
show {file atime f.txt 1000000001; file atime f.txt}
show {file mtime Sub 1000000002; file mtime Sub}
show {file owned f.txt}
show {file owned nope}

show {file delete Sub}
show {file mkdir f.txt/x}
show {file mkdir f.txt}
show {file rename Sub f.txt}
show {file rename nope other}
show {file rename Sub Sub/x}
show {file copy nope other}
show {open nope}
show {open nope/x w}
show {file size nope}
show {file mtime nope}
show {cd nope}
show {cd f.txt}
show {file delete nope}
show {file attributes nope}

show {string length [file extension [file tempdir]]}
show {set directory [file tempdir ./mine]; regsub {_[^_]*$} $directory _}
show {string length [regsub {.*_} $directory {}]}
show {
    set channel [open lines w]
    set translation [fconfigure $channel -translation]
    puts $channel one; puts $channel two; close $channel
    list $translation [file size lines]
}
show {set channel [open lines]; set text [read $channel]; close $channel; set text}

if {$tcl_platform(platform) eq "windows"} {
    show {file attributes f.txt}
    foreach {name value} {
        -readonly 1 -hidden 1 -system 1 -archive 0 -longname x -shortname x -hidden bad -foo 1
    } {
        show [list file attributes f.txt $name $value]
        show {file attributes f.txt -readonly}
        show {file attributes f.txt -hidden}
    }
    show {lsort [glob {[f-l]*}]}
    show {glob -types hidden *}
    show {file writable f.txt}
    show {file attributes f.txt -hidden 0 -system 0 -readonly 0}
    show {file attributes SUB/INNER -longname}
    show {file attributes [string index [pwd] 0]:/ -hidden}
    show {file attributes $env(SystemRoot) -longname}
    show {set channel [open f.txt a]; file delete f.txt}
    show {file rename f.txt g.txt}
    show {close $channel; file delete f.txt; file exists f.txt}
} else {
    foreach name {-group -owner -permissions} {show [list file attributes f.txt $name]}
    show {file attributes f.txt -permissions 0400; file writable f.txt}
    show {file link soft f.txt; file type soft}
    show {file readlink soft}
    show {string map [list [file normalize .] HERE] [file normalize soft]}
    show {file link up Sub; string map [list [file normalize .] HERE] [file normalize up/inner]}
}
