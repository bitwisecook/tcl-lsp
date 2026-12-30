# sel.py V bins...: Format Selection over every range of lines (#3604): the program does the same afterwards, or nothing changes
import sys,os,subprocess
sys.path.insert(0,'../wlsp');from lsp import S,off
V=sys.argv[1];R=os.environ.get('ROOT','/tmp/steward');T=f'{R}/bin/tclsh{V}';os.makedirs('t/s',exist_ok=True)
G={'if':'proc p {a} {\n  if {$a} {\n puts   1\n } else {\n puts    2\n}\n}\np 0\np 1\n',
'str':'proc p {} {\n set x "a  \n   b  \n  c"\n   puts   $x\n}\np\n',
'brace':'set x {a  \n   b {  \n  c }\n}\nputs   $x\n',
'bs':'proc show args {puts $args}\nshow   a \\\n    b  \\\n  c\nputs    d\n',
'sw':'proc p {a} {\n switch   $a {\n   x {\n puts   1 }\n   default   {puts 2\n }\n }\n}\np x\np y\n',
'cmt':'proc p {} {\n  # a  \\\n   b\n puts   1\n   # {\n puts  2\n   # }\n}\np\n',
'sub':'set z 1\nputs   [list a \\\n   [set   z 5\n incr   z  ] \\\n  "b  \n  c"]\nputs   $z\n',
'ns':'namespace eval n {\nvariable   v 1\nproc p {} {\nvariable v\nforeach i {1 2} {\nputs   $i$v\n}\n}\n}\nn::p\n',
'expr':'set a 1\nif {$a == 1 &&\n   "x  \n  y" ne "x"} {\nputs   ok\n}\n'}
def tc(s,n):
    p=f't/s/{n}.tcl';open(p,'w').write(s);r=subprocess.run([T,p],capture_output=True,text=True,timeout=20);return r.stdout,r.returncode
for b in sys.argv[2:]:
    s=S(b,os.path.abspath('t/s'));n=ch=0;bad=[]
    for g,t in G.items():
        w=tc(t,'o');f=g+'.tcl';s.open(f,t);s.settle(f);L=t.split('\n');seen={}
        for i in range(len(L)-1):
            for j in range(i,len(L)-1):
                for a,z in ((0,len(L[j])),(len(L[i])//2,len(L[j])//2 if j>i else len(L[j]))):
                    e=s.rq('textDocument/rangeFormatting',{'textDocument':{'uri':s.u(f)},'range':{'start':{'line':i,'character':a},'end':{'line':j,'character':z}},'options':{'tabSize':4,'insertSpaces':True}});n+=1
                    if not isinstance(e,list):
                        if e:bad.append((g,i,j,str(e)[:60]))
                        continue
                    x=t
                    for r in sorted(e,key=lambda r:-off(t,r['range']['start'])):x=x[:off(t,r['range']['start'])]+r['newText']+x[off(t,r['range']['end']):]
                    if x==t:continue
                    ch+=1
                    if x not in seen:seen[x]=tc(x,'n')
                    if seen[x]!=w:bad.append((g,i+1,j+1,a))
    s.close();print(b,'selections',n,'changed',ch,'wrong',len(bad),bad[:14])
