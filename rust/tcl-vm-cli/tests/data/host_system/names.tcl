# What the host's own rules decide about names: whether case counts, how a name
# is stored, and which entries a pattern lists.
proc show {script} {
    set code [catch {uplevel #0 $script} result]
    puts "$script => $code [list $result]"
}
proc touch {name} {close [open $name w]}

file mkdir Sub/Deep Other
foreach name {File.txt other.TXT .dot Sub/x.c run.exe Sub/.hidden} {touch $name}

foreach pattern {
    * *.txt *.TXT f* F* FILE.TXT file.txt sub/* SUB/X.C S*/* .* .d* */ ./* {[f]*}
    {[F]*} {{file,OTHER}.txt} {{f,S}*} sub/.* zork ../*/File.txt
} {
    show "lsort \[glob -nocomplain [list $pattern]\]"
    show "lsort \[glob -nocomplain -directory . [list $pattern]\]"
    show "lsort \[glob -nocomplain -directory . -tails [list $pattern]\]"
}
foreach types {d f l r w x hidden {f x} {d f}} {
    show "lsort \[glob -nocomplain -types [list $types] *\]"
}
show {lsort [glob -nocomplain -path ./f *]}
show {glob zork}

foreach name {
    File.txt FILE.TXT sub SUB/X.C ./nope/X Sub/../FILE.txt . .. sub/deep/.. {}
} {
    show [list file exists $name]
    show [list file isdirectory $name]
    show [list file isfile $name]
    show [list file executable $name]
    show [list file writable $name]
    show "string map \[list \[file normalize .\] HERE \[file dirname \[file normalize .\]\] ABOVE\] \[file normalize [list $name]\]"
}
proc same {left right} {
    if {[catch {file stat $left a; file stat $right b}]} {return missing}
    expr {$a(dev) == $b(dev) && $a(ino) == $b(ino)}
}
show {same File.txt FILE.TXT}
show {same File.txt ./Sub/../File.txt}
show {same File.txt other.TXT}
show {same Sub sub}

show {file rename File.txt file.TXT; lsort [glob f* F*]}
show {file rename -force Sub SUB; lsort [glob s* S*]}
show {touch CASE; touch case; llength [glob {[cC][aA][sS][eE]}]}
show {file copy CASE Case}
show {file delete CASE; file exists case}

show {file normalize /}
show {file normalize /tmp}
show {file normalize /var}
show {file volumes}
show {file separator}
show {file system .}
foreach name {
    / // /a a/ a//b ./a ../a ~ ~/a c: c:a c:/ c:/a {c:\a} {\\host\share\a} //host/share/a
    //host {a\b} {\a} a.b/c .a a. con nul: //?/c:/a {\\.\pipe\x}
} {
    foreach member {pathtype split dirname tail rootname extension nativename} {
        show [list file $member $name]
    }
    show [list file join a $name]
    show [list file join $name b]
    show [list file join a $name b]
}
