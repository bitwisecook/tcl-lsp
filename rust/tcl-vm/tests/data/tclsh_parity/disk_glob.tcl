# `glob`: which names each pattern gives, their order across patterns, the
# options and the errors. The host lists a directory in its own order, so the
# names of a wildcard are sorted here, or are one of a kind.
# `@` in a case is a scratch directory of the script's own, and shows as `@`.
set scratch /tmp/disk-parity-[expr {int(rand()*1e9)}]-[clock clicks]
file mkdir $scratch
set home [pwd]
cd $scratch
set env(HOME) $scratch/d
proc row {label script} {
    global scratch
    set status [catch {uplevel #0 [string map [list @ $scratch] $script]} result]
    set code {}
    if {$status} {set code $::errorCode}
    puts [string map [list $scratch @] [list $label $status $result $code]]
}
proc sorted {args} {lsort [uplevel #0 [linsert $args 0 glob]]}
file mkdir d/e d/f/g ./~t/in {b[r]} z
foreach name {a.c b.c c.h .hid d/x.c d/e/y.c d/f/y.c d/f/g/z.c ./~t/in/w {b[r]/q} {br{c}} run} {
    close [open [file join $scratch $name] w]
}
foreach {name mode} {a.c 0644 b.c 0600 c.h 0444 run 0755} {file attributes $name -permissions $mode}
file link -symbolic ld d
file link -symbolic lf a.c
file mkdir nowhere
file link -symbolic gone nowhere
file delete nowhere
file mkdir empty

foreach {label script} {
    none                {glob}
    none-quiet          {glob -nocomplain}
    empty               {glob {}}
    empty-two           {glob {} a.c}
    plain               {glob a.c}
    plain-missing       {glob nope}
    plain-missing-two   {glob nope nada}
    plain-quiet         {glob -nocomplain nope nada}
    plain-twice         {glob a.c a.c}
    plain-path          {glob d/x.c d/e d/nope}
    dangling            {glob gone}
    order               {glob c* a* b.c c.*}
    order-found         {glob nope c.* nope a.*}
    all                 {sorted *}
    hidden              {sorted .*}
    hidden-named        {glob .h*}
    hidden-class        {glob -nocomplain {[.]hid}}
    question            {glob ?.h}
    class               {sorted {[ab].c}}
    quoted              {glob {b\[r\]} {\a.c} {a\.c}}
    quoted-brace        {glob {br\{c\}}}
    quoted-separator    {glob {d\/x.c} {d\/x*}}
    braces              {glob {{c,a}.*}}
    braces-plain        {glob {d/{x.c,e,none}}}
    braces-nested       {glob {{a,{c,b}}.*}}
    braces-paths        {glob {{d/e,d/f}/y.c} {d/{f/g,e}/*.c}}
    braces-empty        {glob {a{,.c}}}
    braces-quoted       {glob {{a\,,a}.c}}
    braces-open         {glob "a\{b"}
    braces-open-quiet   {glob -nocomplain a.c "a\{b"}
    braces-close        {glob "a\}b"}
    braces-close-quiet  {glob -nocomplain a.c "a\}b"}
    sub                 {sorted */y.c}
    sub-deep            {sorted d/*/*.c}
    sub-two             {sorted */*/*.c}
    sub-link            {glob ld/x* l?/x*}
    sub-dangling        {glob -nocomplain gone/*}
    sub-file            {glob -nocomplain a.c/*}
    trailing            {glob d/ d// a.c/}
    trailing-wild       {glob e*/}
    doubled             {glob d//x.c d//x* ?//x.c}
    dot                 {glob . ./a.c ./a* ..//*/none a*/.. d/. d/..}
    dot-parts           {glob ./a.c ./a* d/. d/.. d/../a.c}
    root                {glob /}
    root-two            {glob //}
    root-three          {glob ///}
    root-name           {glob /tmp}
    root-wild           {glob /tm?}
    root-doubled        {glob //tmp}
    root-doubled-wild   {glob -nocomplain //tm?}
    absolute            {glob @/a.c @/a* @/d/x.c}
    home                {glob ~ ~/x.c}
    home-wild           {glob -nocomplain ~/x*}
    home-none           {glob ~no-such-user}
    home-none-quiet     {glob -nocomplain a.c ~no-such-user/x*}
    home-directory      {glob -nocomplain -directory ~ x*}
    home-tails          {glob -nocomplain -directory ~ -tails x*}
    tilde-name          {sorted -nocomplain {[~]*}}
    tilde-sub           {sorted -nocomplain */in}
    directory           {glob -directory d x* e/y.c e/*}
    directory-slash     {glob -directory d/ x* x.c}
    directory-abbrev    {glob -d d x*}
    directory-empty     {glob -directory {} a.c a*}
    directory-pattern   {glob -directory {b[r]} *}
    directory-none      {glob -directory nope *}
    directory-itself    {glob -directory d {}}
    directory-itself-no {glob -nocomplain -directory nope {}}
    directory-absolute  {glob -directory d -nocomplain /x* /x.c}
    directory-two       {glob -directory d -directory e *}
    directory-path      {glob -path d -directory e *}
    directory-missing   {glob -directory}
    tails               {glob -directory d -tails x* e/y.c e/*}
    tails-slash         {glob -directory d/ -tails x* x.c}
    tails-itself-slash  {glob -directory d -tails /}
    tails-absolute      {glob -directory @/d -tails x* /x*}
    tails-root          {glob -directory / -tails tm?}
    tails-alone         {glob -tails *}
    path                {glob -path d/x *}
    path-plain          {glob -path d/x .c}
    path-top            {sorted -path a *}
    path-top-tails      {glob -path a -tails *}
    path-tails          {glob -path d/x -tails *}
    path-directory      {glob -path d/ x*}
    path-directory-tail {glob -path d/ -tails x*}
    path-root           {glob -path /tm p ?}
    path-quoted         {glob -path {b[} *}
    path-quoted-brace   {glob -path "br\{" *}
    path-two            {glob -path a -path b *}
    path-after          {glob -directory a -path b *}
    path-missing        {glob -path}
    path-none           {glob -path d/q *}
    join                {sorted -join d * *.c}
    join-one            {glob -join d x*}
    join-none           {glob -join}
    join-none-found     {glob -join nope *}
    join-directory      {sorted -join -directory d * y.c}
    join-path           {glob -join -path d/ e y*}
    join-path-stem      {glob -join -path d/ {[f]} g *}
    types-directory     {sorted -types d *}
    types-file          {sorted -types f *}
    types-link          {sorted -types l *}
    types-either        {sorted -types {d l} *}
    types-perm          {sorted -types x *}
    types-kind-perm     {sorted -types {f x} *}
    types-readonly      {sorted -types readonly *.*}
    types-hidden        {sorted -types hidden *}
    types-hidden-file   {sorted -types {f hidden} *}
    types-pipe          {glob -nocomplain -types {p s b} *}
    types-char          {glob -types c /dev/nul?}
    types-plain         {glob -types d d a.c ld}
    types-plain-link    {glob -types l gone lf d ld}
    types-directory-own {glob -types d -directory d {}}
    types-directory-not {glob -nocomplain -types f -directory d {}}
    types-sub           {sorted -types f */*.c}
    types-empty         {glob -types {} a*}
    types-mac           {glob -types TEXT a.c}
    types-mac-long      {glob -types {{macintosh type TEXT} {macintosh creator ABCD}} a.c}
    types-mac-two       {glob -types {TEXT ABCD} a.c}
    types-bad           {glob -types {d q} *}
    types-bad-two       {glob -types {foo bar7x} *}
    types-bad-list      {glob -types "\{" *}
    types-missing       {glob -types}
    option-bad          {glob -foo *}
    option-ambiguous    {glob -t d *}
    option-dash         {glob - *}
    option-end          {glob -nocomplain -- -x}
    option-after        {glob -nocomplain a.c -types d}
} {
    row $label $script
}
cd $home
file delete -force $scratch
