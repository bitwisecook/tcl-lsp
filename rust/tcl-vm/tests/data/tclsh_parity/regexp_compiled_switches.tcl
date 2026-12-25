# A compiled lmap keeps its body's result (#2763).
if {$tcl_version >= 8.6} {
    puts [lmap option {-nocase -nocase} {regexp $option -- A a}]
    puts [lmap x {1 2 3} {if {$x == 2} continue; regexp $x 3}]
    proc mapped {} {lmap x {a b} {string toupper $x}}
    puts [mapped]
    puts [catch {lmap x {1 2} {error "no $x"}} message]:$message
} else {
    puts "no lmap"
}
# The compiler takes any abbreviation of a literal -nocase, which the command
# itself refuses.
proc literals {} {
    list [regexp -n A a] [regexp -no A.b axb] [regexp -nocas -- A a] \
        [regexp -n -nocase A.* ab] [regexp -n -- -A -a]
}
puts [catch literals message]:$message
foreach option {-n -no -nocas -nocase} {
    puts "$option [catch {regexp $option -- A a} message]:$message"
}
proc refused {body} {puts "$body: [catch $body message]:$message"}
refused {regexp -n -A a}
refused {regexp -n A a whole}
refused {regexp -exp A a}
refused {regexp -n -line A a}
refused {regsub -n A a b}
