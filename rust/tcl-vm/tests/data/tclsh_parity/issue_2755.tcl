# #2755: 9.1's `unicode` ensemble and `::tcl::unsupported::grapheme`.
if {[info tclversion] < 9.1} {puts "[catch {unicode tonfc a} m] $m [info commands ::tcl::unsupported::grapheme]"; exit}
fconfigure stdout -encoding utf-8
proc t s {
    set c [catch {uplevel #0 $s} m o]
    set esc {}
    foreach ch [split $m {}] {scan $ch %c n; append esc [expr {$n > 126 ? [format <%X> $n] : $ch}]}
    puts "$c $esc[expr {$c ? " | [dict get $o -errorcode]" : {}}]"
}
interp alias {} gr {} ::tcl::unsupported::grapheme
t {unicode tonfc e\u0301}
t {unicode tonfd \u00E9}
t {unicode tonfkc \uFF21}
t {unicode tonfkd \uFB03}
t {unicode tonfc -profile replace a\uD800}
t {unicode tonfc -p replace \uD800}
t {unicode tonfc -profile strict a\uD800}
t {unicode tonfd ab\uDC00c}
t {unicode tonfc -profile tcl8 a}
t {unicode tonfc -profile bogus a}
t {unicode tonfc -foo x a}
t {unicode tonfc}
t {unicode tonfc a b}
t {unicode tonfc a b c d}
t {unicode}
t {unicode foo}
t {unicode tonf a}
t {unicode tonfc 12}
t {unicode tonfc {}}
t {unicode tonfd \uAC01}
set s e\u0301\U1F1EB\U1F1F7x
t {gr length $s}
t {gr index $s 0}
t {gr index $s end-1}
t {gr index $s 9}
t {gr index $s -1}
t {gr offset $s 1}
t {gr offset $s end}
t {gr offset $s 7}
t {gr range $s -2 1}
t {gr range $s 1 end}
t {gr range $s 2 1}
t {gr range $s 0 99}
t {gr reverse $s}
t {gr split $s}
t {gr split {a b}}
t {gr length {}}
t {gr split {}}
t {gr reverse {}}
t {gr length \r\n}
t {gr length a\u094D\u0915}
t {gr length \U1F468\u200D\U1F469\u200D\U1F467}
t {gr length \uD800\uDC00}
t {gr reverse a\uD800b}
t {gr index a x}
t {gr range a 0 x}
unset -nocomplain i
t {gr next $s i}
t {set i}
t {gr next $s i}
t {set i}
t {gr next $s i}
t {gr next $s i}
t {set i}
unset i
t {gr prev $s i}
t {set i}
t {gr prev $s i}
t {gr prev $s i}
t {gr prev $s i}
t {set i}
set i 1
t {gr next $s i}
t {set i}
set i end
t {gr prev $s i}
t {set i}
set i 99
t {gr prev $s i}
t {set i}
set i 99
t {gr next $s i}
t {set i}
set i foo
t {gr next $s i}
t {gr prev $s i}
set i -4
t {gr next $s i}
t {set i}
t {gr next $s a(1)}
t {set a(1)}
t {gr next}
t {gr next a}
t {gr range a 0}
t {gr index a}
t {gr length}
t {gr}
t {gr bogus}
t {gr le abc}
t {::tcl::unsupported::grapheme length}
t {::tcl::unsupported::grapheme}
t {rename unicode u2; u2 tonfc}
