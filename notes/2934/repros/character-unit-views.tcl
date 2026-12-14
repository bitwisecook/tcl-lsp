encoding system utf-8
set music [encoding convertfrom utf-8 [binary format H* f09d849e]]
set s a${music}b
set classifier is
set fail -1
set member [string $classifier alpha -failindex fail "a${music}!"]
puts [list command-alpha $member $fail]
puts [list command-alnum [string $classifier alnum "${music}x"]]
proc compiled {subject} {
    set alpha [string is alnum $subject]
    return $alpha
}
puts [list compiled-alnum [compiled "${music}x"]]
puts [list object-glob [string match a?b $s] [string match a??b $s] [string match a????b $s]]
puts [list utf-glob [lsearch -glob [list $s] a?b] [lsearch -glob [list $s] a????b]]
set code [catch {string reverse $s} reverse]
if {$code == 0} {
    binary scan [encoding convertto utf-8 $reverse] H* reverse
}
puts [list reverse $code $reverse]
set accent [format %c 233]
puts [list bmp [string length "${accent}x"] [string $classifier alpha $accent] [string match ?x "${accent}x"]]
