# `env` reads and writes the environment in the system encoding.
proc codes s {set r {}; foreach c [split $s {}] {lappend r [format %x [scan $c %c]]}; join $r ,}
proc t script {
    set code [catch {uplevel #0 $script} result]
    puts "$script: $code|[codes $result][expr {$code ? "|[codes $::errorCode]" : ""}]"
}
encoding system iso8859-1
t {set env(P_HIGH) \u00e9x}
t {set env(P_HIGH)}
t {set env(P_STRAY) \u0080\u00ff}
t {set env(P_CUT) a\u00e2\u0082}
t {set env(P_LACKS) z}
t {set env(P_LACKS) a\u20acb}
t {set env(P_LACKS)}
t {array set env [list P_ONE \u20ac P_TWO b]}
t {array names env P_TWO}
t {set env(P_NUL) a\u0000b}
t {set env(P_NUL)}
t {set env(P\u00ff) \u00fe}
t {set env(P\u20ac) q}
t {set env(P\u20ac)}
t {unset env(P\u00e9)}
encoding system utf-8
foreach name {P_HIGH P_STRAY P_CUT P_LACKS P\\u00ff} {t "set env($name)"}
t {set env(P\u00ff) x}
t {llength [array names env P\u00ff]}
t {unset env(P\u00ff)}
t {llength [array names env P\u00ff]}
t {set env(P_WIDE) \u20ac}
t {set env(P_WIDE)}
encoding system iso8859-1
t {set env(P_WIDE)}
encoding system shiftjis
t {set env(P_WIDE)}
t {set env(P_WIDE) \u3042}
encoding system iso8859-1
t {set env(P_WIDE)}
