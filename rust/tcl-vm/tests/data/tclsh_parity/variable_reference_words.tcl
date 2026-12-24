# #2996 C176: a command argument word that starts `${name}(` or `$name\(` is
# a variable read followed by literal text, not an element of an array
# named `{name}` or `name\`. Only a whole `$name(key)` word is an element.
set n a
array set a {z 1}
set k z
puts [list ${n}(z)]
puts [list $n\(z)]
puts [list ${n}(z) x]
puts [list x${n}(z) "${n}(z)" ${n}]
set r ${n}(z)
puts $r
puts [list $a(z) ${a(z)} $a($k)]
puts [catch {list $n(z)} m]/$m
puts [catch {string length $n(z)} m]/$m
proc p {} {
    set n b
    array set b {q 2}
    list ${n}(q) $b(q) $n\(q) [catch {string length $n(q)} m]/$m
}
puts [p]
