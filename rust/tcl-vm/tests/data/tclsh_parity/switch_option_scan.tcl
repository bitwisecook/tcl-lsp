proc t {label script} {
    set code [catch {uplevel #0 $script} m]
    puts "$label: $code [list $m]"
}
proc v {x} {return $x}
set d -exact
set n -nocase
t cmd-option {switch [v -exact] {-exact {set r hit} default {set r miss}}}
t cmd-plain {switch [v abc] {abc {set r hit} default {set r miss}}}
t cmd-bad {switch [v -bogus] {-bogus {set r hit} default {set r miss}}}
t cmd-dashdash {switch -- [v -exact] {-exact {set r hit} default {set r miss}}}
t cmd-words {switch [v -exact] -exact {set r hit} default {set r miss}}
t interp-prefix {switch "[v -]x" {-x {set r hit} default {set r miss}}}
t interp-lit {switch "a[v x]" {ax {set r hit} default {set r miss}}}
t var-option {switch $d {-exact {set r hit} default {set r miss}}}
t inproc {proc p {} {switch [v -nocase] {-nocase {return hit} default {return miss}}}; p}
t inproc-bad {proc q {} {switch [v -zz] {-zz {return hit} default {return miss}}}; q}
t inproc-words {proc w {} {switch [v -glob] -glob {return hit} default {return miss}}; w}
t too-few {switch abc}
t too-few-opt {switch -glob abc}
t only-opts {switch -exact -glob}
t last-mode {switch -glob -exact a* {a* {set r exact} default {set r glob}}}
t two-words {switch -exact abc {abc {set r hit}}}
t lit-dash {switch -glob {-x {set r hit} default {set r miss}}}
t odd-words {switch abc a b c}
t odd-list {switch abc {a b c}}
t nocase-84 {switch -nocase abc {ABC {set r hit} default {set r miss}}}
t dashdash-only {switch -- -x {-x {set r hit}}}
