. /tmp/claude-0/s/686306925273/scratchpad/rev72/t.sh
export BB="v227 j1 k6"
t 'set v n\ntry {error a} on error $v {}\nputs [if 1 {set $v 5}]\n'
t 'set v n\ntry {error a} on error $v {}\nputs [catch {foo x}]\n'
t 'set v n\ntry {error a} on error $v {}\nputs [set n]\nfoo $v\n'
t 'proc p {} {\nset v n\ntry {error a} on error $v {}\nset v 5\nputs $v$n\n}\np\n'
t 'proc p {} {\ntry {error a} on error $v {}\n}\np\n'
t 'proc p {} {\ntry {puts a} on error $v {}\nputs $v\n}\np\n'
t 'proc p {} {\ntry {puts a} on error "$v" {puts $v}\nputs $v\n}\np\n'
