set b local0.;set a HTTP::uri;when HTTP_REQUEST {if {[$a] starts_with "/a"}{log $b [$a];log $b [$a];log $b [$a];$a [string map {/a /b} [$a]]};log $b [$a];log $b [$a]}
