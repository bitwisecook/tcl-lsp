# `exec` reads its words as `TclCreatePipeline` does: commands between `|` and
# `|&`, redirections to and from files, channels and text, and `&`.
# The child's pid and the names of channels are masked.
set home [pwd]
set d /tmp/exec-parity-[expr {int(rand()*1e9)}]-[clock clicks]
file mkdir $d
cd $d
proc t {args} {
    set ::errorCode NONE
    set status [catch {uplevel #0 $args} result]
    regsub {(CHILD[A-Z]+) [0-9]+} $::errorCode {\1 PID} code
    if {![string match "*file\[012\]\"*" $result]} {
        regsub {channel "file[0-9]+"} $result {channel "FILE"} result
    }
    puts [list $status $result $code]
}
proc rd {f} {set h [open $f]; set r [read $h]; close $h; return $r}
proc wr {f s} {set h [open $f w]; puts -nonewline $h $s; close $h}
wr in "one\ntwo\n"
puts simple
t exec echo a | cat
t exec echo a b |cat
t exec echo |cat b
t exec |cat
t exec |cat b
t exec echo a | tr a b | tr b c
t exec sh -c {echo o; echo e >&2} |& tr oe xy
t exec sh -c {echo o; echo e >&2} | tr oe xy
t exec cat << hello
t exec cat <<hello | tr l L
t exec cat < in
t exec cat <in
t exec < in cat
t exec cat < in << x
t exec cat << x < in
t exec cat <
t exec cat <<
t exec cat >
t exec cat >>
t exec cat 2>
t exec cat <@
t exec cat >@
t exec cat >&
t exec cat 2>@1 x
t exec cat | 
t exec cat |&
t exec | cat
t exec cat | | cat
t exec cat | < in
t exec < in
t exec &
t exec 2foo
t exec 2foo x
t exec echo 2foo 2 <x
t exec cat < nofile
t exec cat > nodir/x
t exec cat <@ nochan
t exec cat <@stdout
t exec echo x >@stdin
t exec cat <@ stdin << q
puts out
t exec echo x > o1; t rd o1
t exec echo y >> o1; t rd o1
t exec echo z >o1; t rd o1
t exec sh -c {echo o; echo e >&2} >& o2; t rd o2
t exec sh -c {echo o; echo e >&2} >>&o2; t rd o2
t exec sh -c {echo o; echo e >&2} 2> o3; t rd o3
t exec sh -c {echo o; echo e >&2} 2>>o3; t rd o3
t exec sh -c {echo o; echo e >&2} > o4 2> o5; t rd o4; t rd o5
t exec sh -c {echo o; echo e >&2} 2>@1
t exec sh -c {echo o; echo e >&2} > o6 2>@1; t rd o6
t exec sh -c {echo o; echo e >&2} 2>@ stdout
t exec sh -c {echo o; echo e >&2} > o7 > o8; t rd o7; t rd o8
t exec sh -c {echo o; echo e >&2} >& o9 > o10; t rd o9; t rd o10
t exec sh -c {echo o; echo e >&2} >>@ o9
t exec echo > o11 |; t file exists o11
puts chans
set f [open c1 w]; puts $f first
t exec echo mid >@ $f
puts $f last; close $f; t rd c1
set f [open c1 a]
t exec sh -c {echo o; echo e >&2} >&@$f
close $f; t rd c1
set f [open c1 w]; t exec cat <@$f; t exec cat <@ $f; close $f
set f [open in r]; t exec cat <@$f; t read $f; t eof $f; close $f
set f [open in r]; t gets $f; t exec cat <@$f; t read $f; close $f
set f [open in r]; t exec echo a >@$f; close $f
set f [open rw w+]; puts $f abc; flush $f; seek $f 0; t exec cat <@$f; close $f
puts exits
t exec sh -c {exit 3}
t exec sh -c {echo o; exit 3}
t exec sh -c {echo o; echo e >&2; exit 3}
t exec sh -c {exit 3} | cat
t exec sh -c {exit 3} | sh -c {exit 4}
t exec sh -c {exit 3} | true
t exec sh -c {kill -9 $$} | sh -c {exit 4}
t exec sh -c {exit 4} | sh -c {kill -9 $$}
t exec sh -c {kill -9 $$} | sh -c {kill -15 $$}
t exec yes | head -1
t exec nosuchprog
t exec echo a | nosuchprog
t exec nosuchprog | cat
t exec {} x
puts bytes
encoding system utf-8
t exec printf {a\r\nb\rc\n}
t exec printf {a\n\n}
t exec printf {\303\251\377x}
t exec sh -c {printf 'a\r\nb\303\377' >&2}
t exec cat << "h\u00e9\u20ac"; t exec printf %s "h\u00e9\u20ac"
encoding system iso8859-1
t exec cat << "h\u00e9"; t exec printf %s "h\u00e9"
t exec cat << "\u20ac"; t exec printf %s "\u20ac"
encoding system utf-8
t exec cat << "a\0b"
t exec echo "a\0b"
t exec cat << "a\nb\n"
t exec -- cat << -x
t exec -keepnewline echo a | cat
puts background
# The first command writes once the pipeline is already in the background.
t regexp {^[0-9]+$} [exec sh -c {sleep 0.1; echo bg} > b1 &]
t file size b1; after 400; t rd b1
t regexp {^[0-9]+ [0-9]+$} [exec sleep 0 | sleep 0 &]
t exec | &
t exec echo a &b | cat
t exec nosuch &
t exec
t exec --
cd $home
file delete -force $d
