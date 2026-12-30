fconfigure stdout -encoding ascii
proc h s {set r {}; foreach c [split $s {}] {lappend r [format %x [scan $c %c]]}; return $r}
proc t {n b} {puts "$n: [catch {uplevel #0 $b} r] $r"}
t esc {h \uD83D\uDE02}
t len {string length \uD83D\uDE02}
t esc4 {h \uDE02\uD83D\uDE02\uD83D}
t q {h "a\uD83D\uDE02"}
t app {set a \uD83D; append a \uDE02; list [string length $a] [h $a]}
t int {set a \uD83D; set b \uDE02; list [string length $a$b] [h $a$b] [string length [string cat $a $b]]}
t join {string length [join [list \uD83D \uDE02] {}]}
t fmt {string length [format %c%c 0xd83d 0xde02]}
t fmt1 {h [format %c 0x1f602]}
t eq {string equal \uD83D\uDE02 \U1F602}
t cmp {string compare \uD83D\uDE02 \U1F602}
t subst {h [subst {\uD83D\uDE02}]}
t idx {h [string index \uD83D\uDE02 0]}
t rng {h [string range x\uD83D\uDE02y 1 2]}
t rev {h [string reverse \uDE02\uD83D]}
t rep {h [string replace \uD83Dx\uDE02 1 1]}
t map {h [string map {x {}} \uD83Dx\uDE02]}
t reg {h [regsub x \uD83Dx\uDE02 {}]}
t cto {binary scan [encoding convertto -profile tcl8 utf-8 \uD83D\uDE02] H* z; set z}
t ctos {encoding convertto -profile strict utf-8 \uD83D\uDE02}
t ctor {binary scan [encoding convertto -profile replace utf-8 \uD83D\uDE02] H* z; set z}
t cto8 {binary scan [encoding convertto utf-8 \uD83D\uDE02] H* z; set z}
t cto16 {binary scan [encoding convertto -profile tcl8 utf-16be \uD83D\uDE02] H* z; set z}
t c16 {binary scan [encoding convertto -profile tcl8 utf-32be \uD83D\uDE02] H* z; set z}
t cf {h [encoding convertfrom -profile tcl8 utf-8 \xED\xA0\xBD\xED\xB8\x82]}
t cf16 {h [encoding convertfrom -profile tcl8 utf-16be \xD8\x3D\xDE\x02]}
t cfc {h [encoding convertfrom -profile tcl8 cesu-8 \xED\xA0\xBD\xED\xB8\x82]}
t arr {set A(\uD83D\uDE02) 1; info exists A(\U1F602)}
t dict {dict size [dict create \uD83D\uDE02 1 \U1F602 2]}
t list {llength [split \uD83D\uDE02 {}]}
t up {h [string toupper \uD83D\uDE02]}
t trim {h [string trim x\uD83D\uDE02x x]}
t first {string first \uDE02 \uD83D\uDE02}
t lit {set v \uD83D; string length "$v\uDE02"}
set r [subst {\uD83D\uDE02}]; puts [string length $r]
set r [subst {\uD83D}]; puts [format %x [scan $r %c]]
set r [subst -novariables {a\uD83D}]; puts [format %x [scan [string index $r 1] %c]]
set s \uD83D; set r [subst {a$s}]; puts [format %x [scan [string index $r 1] %c]]
set c subst; set r [$c {\uD83D}]; puts [format %x [scan $r %c]]
set v \uD83D
proc hx s {set r {}; foreach c [split $s {}] {lappend r [format %x [scan $c %c]]}; return $r}
set r [subst "\uD83D\\u0041 \\uD83D\\uDE02 \\uD83D\\\uDE02"]; puts [hx $r]
puts [hx [list a\uD83D b\ \uDE02]]; puts [hx [lindex [list "x \uD83D"] 0]]
puts [hx [string trim "\uDE02ab\uDE02" \uDE02]] ; puts [hx [string trim " \uDE02 "]]
puts [hx [string map [list \uDE02 xy A \uD83D] a\uDE02A]]; puts [hx [string map -nocase [list X \uD83D] ax\uDE02]]
puts [hx [string trimleft aab a]][hx [string trimright baa a]][hx [string trimleft \uDE02\uDE02a\uDE02 \uDE02]]
if {[info tclversion] >= 9.0} {puts [hx [string insert a\uD83Db 1 \uDE02]]}
puts [hx [string repeat \uD83D 3]]
    set expected \uD83D\uDE02
    set high \uD83D
    set low \uDE02
    set suffix $high\uDE02
    set prefix \uD83D$low
puts [hx $expected],[hx $suffix],[hx $prefix]
puts [string equal $suffix $expected][string equal $prefix $expected][expr {$prefix eq $expected}]
proc p {} {
    set expected \uD83D\uDE02
    set high \uD83D
    set low \uDE02
    set suffix $high\uDE02
    set prefix \uD83D$low
puts [hx $expected],[hx $suffix],[hx $prefix]
puts [string equal $suffix $expected][string equal $prefix $expected][expr {$prefix eq $expected}]
}
p
