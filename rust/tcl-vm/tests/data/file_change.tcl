set log {}
proc t {script} {
    set ::errorCode NONE
    set code [catch {uplevel #0 $script} message]
    lappend ::log [list $script $code [string map [list $::d/ {}] $message] $::errorCode]
}
proc touch {name} {
    close [open $name w]
}
file mkdir $d/full/sub $d/empty
foreach name {full/sub/file one two} {
    touch $d/$name
}
exec ln -s full $d/link
exec ln -s nowhere $d/dangling
t {file delete $d/full}
t {file exists $d/full/sub/file}
t {file delete -x $d/full}
t {file delete -f $d/one}
t {file delete -- -no-such-file}
t {file delete $d/missing}
t {file delete $d/one $d/full $d/two}
t {list [file exists $d/one] [file exists $d/two]}
t {file delete $d/link $d/dangling $d/empty}
t {list [file exists $d/full/sub/file] [file exists $d/link] [file exists $d/empty]}
t {file delete $d/two/x}
t {file mkdir $d/two}
t {file mkdir $d/two/x/y}
t {file mkdir $d/a/b/c $d/a}
t {file mkdir}
t {file delete}
t {file delete -force}
t {file delete --}
t {file delete -force -force -- $d/full}
t {file exists $d/full}
join $log \n
