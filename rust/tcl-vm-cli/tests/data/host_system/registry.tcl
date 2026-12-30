# The registry command of the 9.1 core. Every key it makes is below $k.
proc t {s} {set c [catch {uplevel #0 $s} r o]; puts "$s => $c [list $r] [expr {$c ? [dict get $o -errorcode] : {}}]"}
set k "HKEY_CURRENT_USER\\Software\\TclHostSystemTest"
tcl::registry delete $k
foreach s {{} -32bit {-32bit keys} -99 nope {keys} {keys a b c} {-64bit keys} {set a b} {get a} {delete} {type a} {values} {broadcast} {broadcast a b} {broadcast a -timeou x} {broadcast a -bad 1} {s HKEY_CURRENT_USER} {keys FOO} {keys FOO\\bar} {keys \\\\nohost\\HKEY_USERS} {keys {\\bad}} {keys HKEY_CURRENT} {keys {\\\\x}} {delete HKEY_USERS} {delete HKEY_USERS\\} {get HKEY_CURRENT_USER\\nope x} {set $k\\a\\b} {keys $k} {keys $k\\a} {keys $k\\a c*} {keys $k\\a b*}} {t "tcl::registry $s"}
foreach {n d ty} {s hello sz e %PATH% expand_sz b "a\x01\xff" binary d 42 dword dn -1 dword du 4294967295 dword be 258 dword_big_endian m {a {b c} d} multi_sz mm {} multi_sz me {a {} b} multi_sz n xyz none l foo link r foo resource_list q 12345678 11 z zz 99 bad x foo badint xx dword badl "\{" multi_sz {} default sz uni \u20ac\U1f600 sz abbr 1 dw nul "a\0b" sz} {
  t [list tcl::registry set $k $n $d $ty]; t [list tcl::registry get $k $n]; t [list tcl::registry type $k $n]
}
t [list tcl::registry set $k plain xx]; t [list tcl::registry type $k plain]
t {lsort [tcl::registry values $k]}; t {lsort [tcl::registry values $k m*]}; t {tcl::registry values $k\\nokey}; t {tcl::registry delete $k nokey}; t {tcl::registry delete $k s}; t {tcl::registry get $k s}; t {tcl::registry type $k s}
t {tcl::registry delete $k\\}; t {tcl::registry keys $k}; t {tcl::registry delete $k\\no\\such}; t {tcl::registry delete $k}; t {tcl::registry keys $k}
t {tcl::registry -32bit set $k\\w x 1}; t {tcl::registry -64bit get $k\\w x}; t {tcl::registry -3 delete $k}
t {package require registry; registry keys HKEY_LOCAL_MACHINE}; t {registry}; t {registry get a}
interp create -safe i
t {i eval {info commands ::tcl::registry}}
t {lsort [lrange [tcl::registry keys HKEY_CLASSES_ROOT] 0 5]}
