# The wrapping encoders check their options as the release does.
foreach a {{} abc {-foo 30 abc} {-foo abc} {-maxlen 4 abc} {-maxlen 86 abc} {-maxlen 5 abcabc} {-maxlen 12 abcabcabcabc} {-maxlen x abc} {-max 5 abc} {-wrapchar x abc} {-wrapchar \n\n abc} {-wrapchar \n\t abc} {-wrapchar \t\n abc} {-wrapchar {} abc} {-wrapchar \nx abc} {-maxlen -1 abc} {-maxlen 5 -wrapchar \r abcabc}} {foreach c {uuencode base64} {puts [list $c $a [catch {eval [linsert [subst $a] 0 binary encode $c]} r] $r $::errorCode]; set ::errorCode {}}}
if {$tcl_version >= 8.6} {foreach data [list \0 \0\0 \0\0\0\0 a ab abcd [string repeat abcd 12]] {
    puts [list [binary encode uuencode $data] [binary encode uuencode -maxlen 10 $data]]
}
}
