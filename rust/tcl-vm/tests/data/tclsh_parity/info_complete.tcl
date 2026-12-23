# `info complete`, and where a script read from stdin is split.
# `~` stands for `$` here, and `%e9` for a character outside ASCII.
lappend scripts "puts a\{" "puts a\{b" "puts \[list {*}\{a\n" "puts {*}\{a\n" "{*}"
lappend scripts "puts {*}\{a\}b" "puts {expand}\{a" "puts \{a\}b\{" "puts \{a\}b\n\{"
lappend scripts "\"a\"b \{" "a \\" "a \\\n" "a \\\\\n" "# c\\\n" "# c \{" "#c\\\nd"
lappend scripts "a; # \{\nb" "puts \[a # \{\]" "puts ~\{a" "puts ~a(\[b" "puts ~a(b"
lappend scripts "puts ~a(\{" "puts a(\{" "puts \"~a(" "a \]" "a \[b\]\]" "\[a \"b\]\""
lappend scripts "\[a \"b\]" "\"\[a \"b\"\]\"" "a%e9 \{" "a\r\n" "a \\\r\n" "" "\n"
lappend scripts "puts \[\[" "\[a {b}c \{" "puts \{*\}\{*\}\{a" "puts \{*\}\"a"
lappend scripts "puts \{*\}\[a" "x\n\{" "a \{\\\}" "a b\\" "\{a\\" "a\0\{"
lappend scripts "puts ~::(\{ x" "a \"~\{" "a \{\n\}\n" "puts ~a(\"" "puts ~a(b\nc"
lappend scripts "puts ~a(\\)" "puts ~a(b) \{" "# c\\\n\n" "# c\\\n\nset a 1"
lappend scripts "# c\\\n\nset a 1\nset b 2" "\[# c\\\n\nset a 1\]"
lappend scripts "\[# c\\\n\nset a 1\] b" "\[# c" "\[# \]" "\[# \]\n" "\[\n" "\[a;b\]"
lappend scripts "\[a;" "\"a\\\n" "\"a\\\n\"" "\{a\\\n" "~a(b\\\n" "~a(~b(c)"
lappend scripts "~a(~b(c))" "~a(\[b)" "~a(\})" "~a(()" "\{*\}\[" "\{*\}" "\{*\};"
lappend scripts "\{*\}\\\n" "\{*\}\\\na" "\[\{*\}\]" "\{* \}\{" "\{*\}a\{" "a\{*\}\{"
lappend scripts "\"\{*\}\"\{" "~{a\{b\}" "~{a\\\}" "~{a\\\}\}" "~" "~ \{" "~~\{"
lappend scripts "~\[" "a \\\n \{" "\{a\}\\\n" "\{a\}\\\nb" "\"a\"\[" "\{a\}~\{"
lappend scripts "\[\{a\}b\] \{" "\[\"a\"b\] \{" "\v\{" "\f\{" "\r\{" "\\\{" "\\\\\{"
lappend scripts "# c\\\n\\" "# c\\"
lappend scripts "a;\{" "a;#\{" "a ;; \{" "~::a(\[" "~a:(\{" "~a::(\["
proc printable {text} {
    string map [list \n <nl> \r <cr> \t <tab> \v <vt> \f <ff> \0 <nul> \u00e9 e9] $text
}
foreach script $scripts {
    set script [string map [list ~ $ %e9 \u00e9] $script]
    puts "[info complete $script] [printable $script]"
}
