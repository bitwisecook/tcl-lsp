### name0 'a"b'
proc f {} {set {a"b} 1; append {a"b} 2; puts [set {a"b}]}
f
### name1 'a b'
proc f {} {set {a b} 1; append {a b} 2; puts [set {a b}]}
f
### name2 'a;b'
proc f {} {set {a;b} 1; append {a;b} 2; puts [set {a;b}]}
f
### name3 'a#b'
proc f {} {set {a#b} 1; append {a#b} 2; puts [set {a#b}]}
f
### name4 '#a'
proc f {} {set {#a} 1; append {#a} 2; puts [set {#a}]}
f
### name5 'a$b'
proc f {} {set {a$b} 1; append {a$b} 2; puts [set {a$b}]}
f
### name6 'a[b'
proc f {} {set {a[b} 1; append {a[b} 2; puts [set {a[b}]}
f
### name7 'a]b'
proc f {} {set {a]b} 1; append {a]b} 2; puts [set {a]b}]}
f
### name8 'a{b}c'
proc f {} {set {a{b}c} 1; append {a{b}c} 2; puts [set {a{b}c}]}
f
### name9 'a\\b'
proc f {} {set {a\b} 1; append {a\b} 2; puts [set {a\b}]}
f
### name10 '{*}a'
proc f {} {set {{*}a} 1; append {{*}a} 2; puts [set {{*}a}]}
f
### name11 'a(b'
proc f {} {set {a(b} 1; append {a(b} 2; puts [set {a(b}]}
f
### name12 'a\tb'
proc f {} {set {a	b} 1; append {a	b} 2; puts [set {a	b}]}
f
### name13 '"a'
proc f {} {set {"a} 1; append {"a} 2; puts [set {"a}]}
f
