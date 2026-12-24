. /tmp/claude-0/s/686306925273/scratchpad/rev72/t.sh
export BB="j1 k6"
t 'proc p {} {\nset v n\nforeach $v {1 2} {}\nputs $n\n}\np\n'
t 'proc p {} {\nset v n\ntry {error a} on error $v {}\nputs $n\n}\np\n'
t 'proc p {} {\nset v n\nforeach $v {1 2} {}\nset v 5\nputs $v$n\n}\np\n'
t 'proc p {} {\nset n 1\nset v n\nforeach $v {1 2} {}\nset n 5\nputs $n\n}\np\n'
t 'proc p {l} {\nset n 1\nset n 41\ndict filter $l script {k w} {expr 1}\nset y 1\nputs $n\n}\np {a b}\n'
