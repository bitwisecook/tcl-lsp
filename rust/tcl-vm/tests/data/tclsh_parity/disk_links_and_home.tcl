# The name of a path that goes through links, of the working directory, and of
# the home directory (#3807).
proc t {args} {
    global base
    set c [catch {uplevel 1 $args} m]
    regsub {^file[0-9]+$} $m channel m
    puts [string map [list $base BASE] "$args -> $c {$m} [expr {$c ? $::errorCode : ""}]"]
}
set home [pwd]
set base /tmp/links-parity-[expr {int(rand()*1e9)}]-[clock clicks]
file mkdir $base/dir/sub
cd $base
close [open dir/f w]
file link link dir
file link chain link
cd dir
file link up ..
file link down sub
cd ..
foreach name {
    link link/ link/. link/x link/f link/nope/x chain/x link/down link/down/x
    link/.. link/../x chain/../x dir/up/.. dir/up/../x dir/up/../.. dir/./up/x
    nope/../link/x nope/../link/../x link/./../x link//down/x dir/down/../f
} {
    t file normalize $name
}
foreach name {link sub .. ../chain ../link/sub ../../dir/../link . ../chain/down} {
    t cd $name
    t pwd
    t file normalize x
    t file normalize ../x
}
cd $base
t cd dir/f
t cd nope
t cd ""
t pwd
set saved $env(HOME)
set env(HOME) $base/link
foreach script {{cd} {pwd} {cd ~} {cd ~/sub} {pwd} {cd ~no-such-user} {open ~/f} {open ~no-such-user/f} {open ~/nope}} {
    eval t $script
}
unset env(HOME)
foreach script {{cd} {cd ~} {open ~/f}} { eval t $script }
set env(HOME) $saved
cd $home
foreach name {dir/up dir/down link chain} { file delete $base/$name }
file delete -force $base
t file exists $base
