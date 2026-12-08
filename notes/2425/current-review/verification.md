# O129 rewrite boundary review

The release-pinned original fixture prints x3y, q3r, u3v, e3f, m3/3n and the literal controls under Tcl 8.6.18 and 9.0.5. The archived source-matched CLI for rust 5d64999c9 rewrites it with profile full. Both interpreters then print x1b}]y and exit with extra characters after close-quote on the following nested case. The original exits zero with empty stderr. The transformed exits one.

The draft consumes each retained command span through the lexer’s existing bracket-boundary scan and advances past it. It retains escape and quoted-word qualification guards. Verify the current product and the adjacent whole-word predicates before shipping. A substring introduced within a brace word cannot close its containing command substitution.
