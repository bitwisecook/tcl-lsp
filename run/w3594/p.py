# p.py V bins...: `tcl format` and `tcl minify` must not change what a program does, and a second `format` must change nothing (#3594 to #3597).
# Words with blanks, newlines, backslashes, `{*}`, comments and quotation marks in odd places, x the place of the word, x padding that makes lines long.
import sys,os,subprocess,itertools,collections
from concurrent.futures import ThreadPoolExecutor
V=sys.argv[1];B=sys.argv[2:];R=os.environ.get('ROOT','/tmp/steward');T=f'{R}/bin/tclsh{V}';v=float(V);os.makedirs('t',exist_ok=True)
N='\n';BS='\\'
W={'plain':'abc','q2':'"a  b"','b2':'{a  b}','bsp':'a\\ ','bspb':'a\\  b','qnl':'"a  \n  b  \n c"','bnl':'{a  \n  b  \n c}','qbs':'"a  \\\n   b"','bbs':'{a  \\\n   b}','semi':'"a;  b"','hash':'"a # b"','mid':'a"b','mid2':'a"b  ','midb':'a{b','var':'"$l  $l"','cmd':'[string  length  "x  y"]','cmdnl':'[set z 5\nincr z]','cmdbs':'[list a \\\n   b]','cmdq':'"n [string length "x  y  z"]  m"','cmdc':'[set z 1 ;# note\nincr z]','esc':'"a\\"  b"','escb':'a\\{b','tab':'"a\t\tb"','trail':'"a  \n\n\n  b"','brk':'"a]  b"','brace':'"a}  {b"','nl':'"\\n  x"','arr':'$ar(k  1)','arrq':'"$ar(k  1)  x"','bvar':'${sp  c}'}
if v>=8.5:W.update({'xq':'{*}"a $l b"','xb':'{*}{a  b}','xv':'{*}$l','xe':'{*}""','xnl':'{*}"\n hi\n"','xc':'{*}[list "a  b" c]','xs':'{*}"a;b  c"'})
P={'arg':'puts [list @]\nputs next','cmd':'show @\nputs next','two':'show @ @\nputs next','in':'show [list @]\nputs next','inq':'puts "r [list @] s"\nputs next','ifb':'if {1} {\nshow @\nputs next\n}','one':'if {1} {show @;puts next}','proc':'proc p {l} {\nupvar 1 ar ar {sp  c} {sp  c}\nshow @\nreturn next\n}\nputs [p $l]','sw':'switch -- a {a {show @} default {}}\nputs next','each':'foreach i {1 2} { show $i @ }\nputs next','cmt':'show @ ;# c  c\nputs next','cmtbs':'# c  c\\ \nshow @\nputs next','cat':'catch {show @} m; puts $m','ev':'eval {show @}\nputs next','bsl':'show \\\n   @ \\\n   z\nputs next'}
E={'eqq':'$b eq "a  b"','eqb':'$b eq {a  b}','rng':'[string range $b 1 \\\nend] eq "  b"','cnl':'[set z 5\nincr z] == 6','nl':'$n == 1\n&& $n < 2','par':'($n == 1) && ($n  <  2)','arr':'$ar(k  1) == 7','fn':'int( $n ) == 1','str':'"$b" eq "a  b"','esc':'"a\\"  b" ne $b','neg':'!($n - 1)','tern':'$n ? "a  b" eq $b : 0'}
if v>=8.5:E['in']='$b in {"a  b" c}'
if v>=9:E.update({'cm':'1 # note\n+ 0','cmq':'$n # a "b\n == 1','cmb':'1 # a  b\n && [string length $b] == 4'})
Q={'if':'if {@} {puts y} else {puts n}','elif':'if {0} {} elseif {@} {puts y} else {puts n}','while':'set k 0\nwhile {(@) && $k < 2} {incr k}\nputs $k','for':'for {set k 0} {(@) && $k < 2} {incr k} {}\nputs $k','expr':'puts [expr {@}]','exset':'set r [expr {@}]\nputs $r'}
PAD={'0':'','long':' && [string length "a long string  with blanks"] == 26 && $n < 100000 && $b ne "something  else" && $n != 77'}
H='set l "x y"\nset b "a  b"\nset n 1\nset {sp  c} 3\narray set ar {{k  1} 7}\nproc show args {puts "[llength $args] <[join $args |]>"}\n'
C={}
for (w,x),(p,q),L in itertools.product(W.items(),P.items(),('','l')):C[f'{p}.{w}{L}']=H+(q.replace('@',x+(' "filler  one" "filler  two" "filler  three" "filler  four" "filler  five" "filler  six" "filler  seven"' if L else '')))+N
for (e,x),(p,q),(d,y) in itertools.product(E.items(),Q.items(),PAD.items()):
    if y and 'cm' in e:y='\n'+y
    C[f'{p}.{e}.{d}']=H+q.replace('@',x+y)+N
def run(a,**k):
    try:r=subprocess.run(a,capture_output=True,text=True,timeout=20,**k);return r.stdout,r.returncode
    except subprocess.TimeoutExpired:return 'timeout',9
def f(k):
    s=C[k];p=f't/{V}-{k}.tcl';open(p,'w').write(s);w=run([T,p]);o={}
    if w[1]:return k,None,{}
    for b in B:
        t=f'{R}/bin/tcl-{b}';bad=[]
        for h in ('format','minify'):
            z=f't/{V}-{b}-{h}-{k}.tcl';g=run([t,h,'--dialect','tcl'+V,p])[0];open(z,'w').write(g)
            if run([T,z])!=w:bad.append(h)
            if h=='format' and run([t,h,'--dialect','tcl'+V,z])[0]!=g:bad.append('twice')
        o[b]=bad
    return k,w,o
with ThreadPoolExecutor(int(os.environ.get('J','6'))) as e:D=list(e.map(f,sorted(C)))
print(V,len(D),'programs,',sum(w is not None for _,w,_ in D),'run')
for b in B:
    c=collections.Counter(h for _,w,o in D if w for h in o[b]);print(' ',b,dict(c))
    for h in ('format','minify','twice'):
        x=[k for k,w,o in D if w and h in o[b]];print('   ',h,len(x),dict(collections.Counter(k.split('.')[1].rstrip('l') if k.split('.')[0] in P else 'E.'+k.split('.')[1] for k in x).most_common(20)),x[:6])
