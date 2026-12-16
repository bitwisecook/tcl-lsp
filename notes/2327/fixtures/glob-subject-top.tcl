set x 1
switch -glob -- [incr x] {2 {puts "two $x"} default {puts other}}
